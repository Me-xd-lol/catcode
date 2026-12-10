//! Agent profiles and skills loaded from Markdown folders.
//!
//! Agents: `./AGENTS/*.md` and `~/.catcode/agents/*.md`
//! Skills: `./SKILLS/*.md` and `~/.catcode/skills/*.md`
//! Project-local (`./`) entries win on name collisions.

use std::fs;
use std::path::{Path, PathBuf};

/// A named instruction profile that can override model/effort for requests.
#[derive(Debug, Clone)]
pub struct AgentProfile {
    pub name: String,
    pub instructions: String,
    pub model: String,
    pub effort: String,
    /// Backing file for file-based agents (None for the built-in main agent).
    pub source: Option<PathBuf>,
}

impl AgentProfile {
    pub fn main_agent() -> Self {
        Self {
            name: "main".to_string(),
            instructions: String::new(),
            model: String::new(),
            effort: String::new(),
            source: None,
        }
    }

    pub fn is_main(&self) -> bool {
        self.source.is_none()
    }
}

/// A reusable instruction bundle from a `.md` file in a SKILLS folder.
#[derive(Debug, Clone)]
pub struct Skill {
    pub id: String,
    pub title: String,
    pub body: String,
}

impl Skill {
    /// First non-heading, non-empty line (short preview for lists).
    pub fn description(&self) -> String {
        for line in self.body.lines() {
            let t = line.trim();
            if !t.is_empty() && !t.starts_with('#') {
                return t.to_string();
            }
        }
        String::new()
    }
}

fn agent_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![PathBuf::from("AGENTS")];
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".catcode").join("agents"));
    }
    dirs
}

fn skill_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![PathBuf::from("SKILLS")];
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".catcode").join("skills"));
    }
    dirs
}

pub fn global_agents_dir() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".catcode").join("agents"))
}

fn md_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .map(|x| x.eq_ignore_ascii_case("md"))
                .unwrap_or(false)
        })
        .collect();
    files.sort();
    files
}

/// Parse an agent `.md` file.
///
/// Format (all optional except body text):
/// ```text
/// # Agent Title
/// model: gpt-4o-mini
/// effort: high
/// You are an expert coder...
/// ```
/// `model:`/`effort:` directive lines are consumed as overrides;
/// the heading and remaining lines become the instructions.
pub fn parse_agent_file(path: &Path) -> Option<AgentProfile> {
    let text = fs::read_to_string(path).ok()?;
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "agent".to_string());
    let mut name: Option<String> = None;
    let mut model = String::new();
    let mut effort = String::new();
    let mut body: Vec<String> = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("model:") {
            model = trimmed[trimmed.len() - rest.len()..].trim().to_string();
            continue;
        }
        if let Some(rest) = lower.strip_prefix("effort:") {
            effort = trimmed[trimmed.len() - rest.len()..].trim().to_string();
            continue;
        }
        if name.is_none() && trimmed.starts_with('#') {
            name = Some(trimmed.trim_start_matches('#').trim().to_string());
            continue;
        }
        body.push(line.to_string());
    }

    Some(AgentProfile {
        name: name.filter(|n| !n.is_empty()).unwrap_or(stem),
        instructions: body.join("\n").trim().to_string(),
        model,
        effort,
        source: Some(path.to_path_buf()),
    })
}

/// All agents: built-in main first, then folder agents (deduped by name,
/// project-local folders first).
pub fn load_agents() -> Vec<AgentProfile> {
    let mut agents = vec![AgentProfile::main_agent()];
    for dir in agent_dirs() {
        for file in md_files(&dir) {
            if let Some(agent) = parse_agent_file(&file)
                && !agents.iter().any(|a| a.name == agent.name)
            {
                agents.push(agent);
            }
        }
    }
    agents
}

/// Find an agent by name (empty name = built-in main).
pub fn find_agent<'a>(agents: &'a [AgentProfile], name: &str) -> Option<&'a AgentProfile> {
    if name.trim().is_empty() {
        return agents.iter().find(|a| a.is_main());
    }
    agents.iter().find(|a| a.name == name)
}

pub fn parse_skill_file(path: &Path) -> Option<Skill> {
    let text = fs::read_to_string(path).ok()?;
    let id = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "skill".to_string());
    let title = text
        .lines()
        .map(|l| l.trim())
        .find(|l| l.starts_with('#'))
        .map(|l| l.trim_start_matches('#').trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| id.clone());
    Some(Skill {
        id,
        title,
        body: text.trim().to_string(),
    })
}

/// All skills from SKILLS folders (deduped by id, project-local first).
pub fn load_skills() -> Vec<Skill> {
    let mut skills: Vec<Skill> = Vec::new();
    for dir in skill_dirs() {
        for file in md_files(&dir) {
            if let Some(skill) = parse_skill_file(&file)
                && !skills.iter().any(|s| s.id == skill.id)
            {
                skills.push(skill);
            }
        }
    }
    skills
}

/// Create a blank agent file in the global agents folder so the user can
/// edit it in their editor. Returns the created path.
pub fn create_agent_file(name: &str) -> Result<PathBuf, String> {
    let dir = global_agents_dir().ok_or_else(|| "could not locate the home directory".to_string())?;
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let slug: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_ascii_lowercase();
    if slug.is_empty() {
        return Err("Agent name needs at least one letter or digit.".to_string());
    }
    let path = dir.join(format!("{slug}.md"));
    if path.exists() {
        return Err(format!("{} already exists.", path.display()));
    }
    let template = format!("# {name}\n\nYou are a helpful agent. Describe your behavior here.\n");
    fs::write(&path, template).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(path)
}

