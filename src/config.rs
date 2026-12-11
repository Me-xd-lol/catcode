use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub const CONFIG_DIR: &str = ".catcode";
pub const LEGACY_CONFIG_DIR: &str = ".thundercode";
pub const LEGACY2_CONFIG_DIR: &str = ".krypton";
pub const CONFIG_FILE: &str = "config.toml";

/// Built-in system prompt used when the user has not set a custom one
/// via `/system set <text>` (stored in `Config::system_prompt`).
pub const DEFAULT_SYSTEM_PROMPT: &str = "You are CatCode CLI, a helpful terminal coding agent.";

/// Which AI provider the agent talks to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProviderKind {
    OpenAi,
    Anthropic,
    OpenRouter,
    Google,
    Meta,
    Mistral,
    DeepSeek,
    Xai,
    Alibaba,
    /// A user-defined custom provider (index into Config's customs list).
    /// Unlimited: add/remove via /customadd and the setup tabs.
    Custom(usize),
}

impl ProviderKind {
    /// Built-in providers (customs are appended dynamically per config).
    pub const BUILTIN: [ProviderKind; 9] = [
        ProviderKind::OpenAi,
        ProviderKind::Anthropic,
        ProviderKind::OpenRouter,
        ProviderKind::Google,
        ProviderKind::Meta,
        ProviderKind::Mistral,
        ProviderKind::DeepSeek,
        ProviderKind::Xai,
        ProviderKind::Alibaba,
    ];

    pub fn label(self, config: &Config) -> String {
        match self {
            ProviderKind::OpenAi => "OpenAI".to_string(),
            ProviderKind::Anthropic => "Anthropic".to_string(),
            ProviderKind::OpenRouter => "OpenRouter".to_string(),
            ProviderKind::Google => "Google".to_string(),
            ProviderKind::Meta => "Meta".to_string(),
            ProviderKind::Mistral => "Mistral".to_string(),
            ProviderKind::DeepSeek => "DeepSeek".to_string(),
            ProviderKind::Xai => "xAI".to_string(),
            ProviderKind::Alibaba => "Alibaba".to_string(),
            ProviderKind::Custom(i) => config.custom_name(i),
        }
    }

    pub fn id(self) -> String {
        match self {
            ProviderKind::OpenAi => "openai".to_string(),
            ProviderKind::Anthropic => "anthropic".to_string(),
            ProviderKind::OpenRouter => "openrouter".to_string(),
            ProviderKind::Google => "google".to_string(),
            ProviderKind::Meta => "meta".to_string(),
            ProviderKind::Mistral => "mistral".to_string(),
            ProviderKind::DeepSeek => "deepseek".to_string(),
            ProviderKind::Xai => "xai".to_string(),
            ProviderKind::Alibaba => "alibaba".to_string(),
            ProviderKind::Custom(i) => format!("custom:{i}"),
        }
    }

    pub fn from_id(id: &str) -> Self {
        if let Some(rest) = id.strip_prefix("custom:") {
            if let Ok(i) = rest.parse::<usize>() {
                return ProviderKind::Custom(i);
            }
        }
        match id {
            "anthropic" => ProviderKind::Anthropic,
            "openrouter" => ProviderKind::OpenRouter,
            "google" => ProviderKind::Google,
            "meta" => ProviderKind::Meta,
            "mistral" => ProviderKind::Mistral,
            "deepseek" => ProviderKind::DeepSeek,
            "xai" => ProviderKind::Xai,
            "alibaba" => ProviderKind::Alibaba,
            "custom" => ProviderKind::Custom(0),
            "custom2" => ProviderKind::Custom(1),
            "custom3" => ProviderKind::Custom(2),
            _ => ProviderKind::OpenAi,
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            ProviderKind::OpenAi => "Official OpenAI API — https://api.openai.com/v1",
            ProviderKind::Anthropic => "Anthropic Claude API — https://api.anthropic.com/v1",
            ProviderKind::OpenRouter => "OpenRouter aggregator — https://openrouter.ai/api/v1",
            ProviderKind::Google => "Google Gemini (OpenAI-compatible) — generativelanguage.googleapis.com/v1beta/openai",
            ProviderKind::Meta => "Meta Llama API — https://api.llama.com/v1",
            ProviderKind::Mistral => "Mistral AI — https://api.mistral.ai/v1",
            ProviderKind::DeepSeek => "DeepSeek — https://api.deepseek.com",
            ProviderKind::Xai => "xAI Grok — https://api.x.ai/v1",
            ProviderKind::Alibaba => "Alibaba Qwen (DashScope compatible-mode) — dashscope-intl.aliyuncs.com/compatible-mode/v1",
            ProviderKind::Custom(_) => "Custom OpenAI-compatible server (add your own via /customadd)",
        }
    }

    pub fn default_base_url(self) -> &'static str {
        match self {
            ProviderKind::OpenAi => "https://api.openai.com/v1",
            ProviderKind::Anthropic => "https://api.anthropic.com/v1",
            ProviderKind::OpenRouter => "https://openrouter.ai/api/v1",
            ProviderKind::Google => "https://generativelanguage.googleapis.com/v1beta/openai",
            ProviderKind::Meta => "https://api.llama.com/v1",
            ProviderKind::Mistral => "https://api.mistral.ai/v1",
            ProviderKind::DeepSeek => "https://api.deepseek.com",
            ProviderKind::Xai => "https://api.x.ai/v1",
            ProviderKind::Alibaba => "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
            ProviderKind::Custom(_) => "",
        }
    }

    /// Fallback model when the config doesn't specify one.
    pub fn default_model(self) -> &'static str {
        match self {
            ProviderKind::OpenAi => "gpt-4o-mini",
            ProviderKind::Anthropic => "claude-3-5-haiku-latest",
            ProviderKind::OpenRouter => "openai/gpt-4o-mini",
            ProviderKind::Google => "gemini-2.0-flash",
            ProviderKind::Meta => "",
            ProviderKind::Mistral => "mistral-small-latest",
            ProviderKind::DeepSeek => "deepseek-chat",
            ProviderKind::Xai => "grok-4",
            ProviderKind::Alibaba => "qwen-plus",
            ProviderKind::Custom(_) => "",
        }
    }

    /// Cycle through a provider list in the given direction (+1 / -1).
    pub fn cycle_in(self, list: &[ProviderKind], dir: i32) -> Self {
        if list.is_empty() {
            return self;
        }
        let idx = list.iter().position(|k| *k == self).unwrap_or(0) as i32;
        list[(idx + dir).rem_euclid(list.len() as i32) as usize]
    }
}

/// Per-provider credentials. Empty `base_url` falls back to the provider default.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Provider {
    /// Display name (only meaningful for custom providers).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub model: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Providers {
    #[serde(default)]
    pub openai: Provider,
    #[serde(default)]
    pub anthropic: Provider,
    #[serde(default)]
    pub openrouter: Provider,
    #[serde(default)]
    pub google: Provider,
    #[serde(default)]
    pub meta: Provider,
    #[serde(default)]
    pub mistral: Provider,
    #[serde(default)]
    pub deepseek: Provider,
    #[serde(default)]
    pub xai: Provider,
    #[serde(default)]
    pub alibaba: Provider,
    #[serde(default)]
    pub custom: Provider,
    #[serde(default)]
    pub custom2: Provider,
    #[serde(default)]
    pub custom3: Provider,
    /// User-added custom providers (unlimited, via /customadd).
    /// The legacy custom/custom2/custom3 fields above are migrated into
    /// this list on load and then ignored.
    #[serde(default)]
    pub customs: Vec<Provider>,
}

/// One MCP (Model Context Protocol) server launched over stdio.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct McpServerConfig {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
}

/// The on-disk config: `~/.catcode/config.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub active_provider: String,
    pub providers: Providers,
    /// Reasoning effort passed to supporting models: low|medium|high|xhigh|max.
    #[serde(default)]
    pub effort: String,
    /// UI theme name (see ui::theme_for).
    #[serde(default)]
    pub theme: String,
    /// Persistent memory facts injected into requests (see /memory).
    #[serde(default)]
    pub memory: Vec<String>,
    #[serde(default)]
    pub memory_enabled: bool,
    /// Active agent profile name ("" = built-in main agent).
    #[serde(default)]
    pub active_agent: String,
    /// Skill ids currently toggled on (see /skills).
    #[serde(default)]
    pub active_skills: Vec<String>,
    /// MCP servers to connect at startup (see /mcp).
    #[serde(default)]
    pub mcp_servers: Vec<McpServerConfig>,
    /// Custom system prompt (see /system). Empty = built-in default.
    #[serde(default)]
    pub system_prompt: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            active_provider: ProviderKind::OpenAi.id().to_string(),
            providers: Providers::default(),
            effort: "medium".to_string(),
            theme: "mono".to_string(),
            memory: Vec::new(),
            memory_enabled: true,
            active_agent: String::new(),
            active_skills: Vec::new(),
            mcp_servers: Vec::new(),
            system_prompt: String::new(),
        }
    }
}

impl Config {
    /// The system prompt actually sent: the user's custom text when set,
    /// otherwise the built-in default.
    pub fn effective_system_prompt(&self) -> String {
        let custom = self.system_prompt.trim();
        if custom.is_empty() {
            DEFAULT_SYSTEM_PROMPT.to_string()
        } else {
            custom.to_string()
        }
    }

    fn home_subdir(dir: &str) -> Result<PathBuf, String> {
        dirs::home_dir()
            .map(|home| home.join(dir).join(CONFIG_FILE))
            .ok_or_else(|| "could not locate the home directory".to_string())
    }

    pub fn path() -> Result<PathBuf, String> {
        Self::home_subdir(CONFIG_DIR)
    }

    fn legacy_path() -> Result<PathBuf, String> {
        Self::home_subdir(LEGACY_CONFIG_DIR)
    }

    fn legacy2_path() -> Result<PathBuf, String> {
        Self::home_subdir(LEGACY2_CONFIG_DIR)
    }

    /// Move the old fixed custom/custom2/custom3 slots into the dynamic
    /// customs list (once), so upgrades keep their custom providers.
    fn migrate_legacy_customs(&mut self) {
        if !self.providers.customs.is_empty() {
            return;
        }
        let legacies = [
            self.providers.custom.clone(),
            self.providers.custom2.clone(),
            self.providers.custom3.clone(),
        ];
        let mut migrated: Vec<Provider> = Vec::new();
        for (idx, legacy) in legacies.into_iter().enumerate() {
            let used = !legacy.api_key.trim().is_empty()
                || !legacy.base_url.trim().is_empty()
                || !legacy.model.trim().is_empty();
            if used {
                let mut p = legacy;
                if p.name.trim().is_empty() {
                    p.name = if idx == 0 {
                        "Custom".to_string()
                    } else {
                        format!("Custom {}", idx + 1)
                    };
                }
                migrated.push(p);
            }
        }
        if !migrated.is_empty() {
            self.providers.customs = migrated;
            self.providers.custom = Provider::default();
            self.providers.custom2 = Provider::default();
            self.providers.custom3 = Provider::default();
            let _ = self.save();
        }
    }

    /// `Ok(None)` when no config file exists yet (first launch).
    /// Migrates legacy `~/.thundercode/` (then `~/.krypton/`) configs to
    /// `~/.catcode/` on first load, keeping the originals as backups.
    pub fn load() -> Result<Option<Config>, String> {
        let path = Self::path()?;
        if !path.exists() {
            let mut migrated = false;
            for legacy in [Self::legacy_path()?, Self::legacy2_path()?] {
                if legacy.exists() {
                    let text = fs::read_to_string(&legacy)
                        .map_err(|e| format!("cannot read {}: {e}", legacy.display()))?;
                    if let Some(dir) = path.parent() {
                        fs::create_dir_all(dir)
                            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
                    }
                    fs::write(&path, &text)
                        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
                    migrated = true;
                    break;
                }
            }
            if !migrated {
                return Ok(None);
            }
        }
        let text =
            fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let mut config: Config =
            toml::from_str(&text).map_err(|e| format!("invalid {}: {e}", path.display()))?;
        config.migrate_legacy_customs();
        Ok(Some(config))
    }

    pub fn save(&self) -> Result<PathBuf, String> {
        let path = Self::path()?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)
                .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        }
        let text =
            toml::to_string_pretty(self).map_err(|e| format!("cannot serialize config: {e}"))?;
        fs::write(&path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        Ok(path)
    }

    /// Factory reset: delete the current and legacy config files, if present.
    pub fn delete_files() -> Result<(), String> {
        for path in [Self::path()?, Self::legacy_path()?, Self::legacy2_path()?] {
            if path.exists() {
                fs::remove_file(&path)
                    .map_err(|e| format!("cannot delete {}: {e}", path.display()))?;
            }
        }
        Ok(())
    }

    pub fn active_kind(&self) -> ProviderKind {
        ProviderKind::from_id(&self.active_provider)
    }

    pub fn provider(&self, kind: ProviderKind) -> &Provider {
        match kind {
            ProviderKind::OpenAi => &self.providers.openai,
            ProviderKind::Anthropic => &self.providers.anthropic,
            ProviderKind::OpenRouter => &self.providers.openrouter,
            ProviderKind::Google => &self.providers.google,
            ProviderKind::Meta => &self.providers.meta,
            ProviderKind::Mistral => &self.providers.mistral,
            ProviderKind::DeepSeek => &self.providers.deepseek,
            ProviderKind::Xai => &self.providers.xai,
            ProviderKind::Alibaba => &self.providers.alibaba,
            ProviderKind::Custom(i) => self
                .providers
                .customs
                .get(i)
                .unwrap_or(&self.providers.custom),
        }
    }

    pub fn provider_mut(&mut self, kind: ProviderKind) -> &mut Provider {
        match kind {
            ProviderKind::OpenAi => &mut self.providers.openai,
            ProviderKind::Anthropic => &mut self.providers.anthropic,
            ProviderKind::OpenRouter => &mut self.providers.openrouter,
            ProviderKind::Google => &mut self.providers.google,
            ProviderKind::Meta => &mut self.providers.meta,
            ProviderKind::Mistral => &mut self.providers.mistral,
            ProviderKind::DeepSeek => &mut self.providers.deepseek,
            ProviderKind::Xai => &mut self.providers.xai,
            ProviderKind::Alibaba => &mut self.providers.alibaba,
            ProviderKind::Custom(i) => self
                .providers
                .customs
                .get_mut(i)
                .unwrap_or(&mut self.providers.custom),
        }
    }

    /// Number of custom providers (at least the ephemeral slot 0).
    pub fn custom_count(&self) -> usize {
        if self.providers.customs.is_empty() {
            1
        } else {
            self.providers.customs.len()
        }
    }

    pub fn custom_name(&self, i: usize) -> String {
        if let Some(p) = self.providers.customs.get(i)
            && !p.name.trim().is_empty()
        {
            return p.name.clone();
        }
        if i == 0 {
            "Custom".to_string()
        } else {
            format!("Custom {}", i + 1)
        }
    }

    /// Grow the customs list so index `i` exists (used when saving the
    /// ephemeral slot 0 or an index past the current end).
    pub fn ensure_custom(&mut self, i: usize) -> &mut Provider {
        while self.providers.customs.len() <= i {
            let n = self.providers.customs.len();
            self.providers.customs.push(Provider {
                name: if n == 0 {
                    "Custom".to_string()
                } else {
                    format!("Custom {}", n + 1)
                },
                ..Provider::default()
            });
        }
        &mut self.providers.customs[i]
    }

    /// All selectable providers: built-ins first, then customs in order.
    pub fn provider_kinds(&self) -> Vec<ProviderKind> {
        let mut v: Vec<ProviderKind> = ProviderKind::BUILTIN.to_vec();
        v.extend((0..self.custom_count()).map(ProviderKind::Custom));
        v
    }

    /// Resolved base URL (falls back to the provider default when empty).
    pub fn base_url(&self, kind: ProviderKind) -> String {
        let url = self.provider(kind).base_url.trim();
        if url.is_empty() {
            kind.default_base_url().to_string()
        } else {
            url.to_string()
        }
    }

    /// Resolved model for a provider (falls back to the provider default).
    pub fn model_for(&self, kind: ProviderKind) -> String {
        let model = self.provider(kind).model.trim();
        if model.is_empty() {
            kind.default_model().to_string()
        } else {
            model.to_string()
        }
    }

    /// Whether setup must be completed: no key, or the resolved base URL / model is empty
    /// (Custom slots and Meta have no built-in defaults, so they always need both).
    pub fn needs_setup(&self) -> bool {
        let kind = self.active_kind();
        if self.provider(kind).api_key.trim().is_empty() {
            return true;
        }
        self.base_url(kind).trim().is_empty() || self.model_for(kind).trim().is_empty()
    }

    /// True when everything required to actually send a request is present.
    pub fn can_send(&self) -> bool {
        !self.needs_setup()
    }

    /// Normalized effort level: "low" | "medium" | "high" | "xhigh" | "max".
    pub fn effort_level(&self) -> &'static str {
        match self.effort.trim().to_ascii_lowercase().as_str() {
            "low" => "low",
            "high" => "high",
            "xhigh" => "xhigh",
            "max" => "max",
            _ => "medium",
        }
    }
}
