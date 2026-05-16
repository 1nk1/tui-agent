use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Config {
    pub claude: ClaudeConfig,
    pub orchestrator: OrchestratorConfig,
    pub obsidian: Option<ObsidianConfig>,
    pub voice: Option<VoiceConfig>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ClaudeConfig {
    pub binary: String,
    pub default_model: String,
    pub max_parallel: usize,
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct OrchestratorConfig {
    pub db_path: PathBuf,
    pub skills_dir: PathBuf,
    pub agents_config: PathBuf,
    pub mcp_config: PathBuf,
    pub workspace_dir: PathBuf,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ObsidianConfig {
    pub vault_path: PathBuf,
    pub bmad_stories_dir: String,
    pub output_dir: String,
    pub adr_dir: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct VoiceConfig {
    pub whisper_binary: String,
    pub model_path: PathBuf,
    pub language: String,
    pub hotkey: String,
}

impl Default for Config {
    fn default() -> Self {
        let home = dirs::home_dir().unwrap_or_default();
        let claude_dir = home.join(".claude");
        let cache = dirs::cache_dir().unwrap_or_default().join("agent-orchestrator");

        Self {
            claude: ClaudeConfig {
                binary: "claude".into(),
                default_model: "claude-sonnet-4-6".into(),
                max_parallel: 4,
                timeout_secs: 1800,
            },
            orchestrator: OrchestratorConfig {
                db_path: cache.join("tasks.db"),
                skills_dir: claude_dir.join("skills"),
                agents_config: claude_dir.join("agents.toml"),
                mcp_config: claude_dir.join("mcp.json"),
                workspace_dir: cache.join("workspaces"),
            },
            obsidian: None,
            voice: None,
        }
    }
}

impl Config {
    pub fn load() -> Result<Self> {
        let config_path = dirs::config_dir()
            .unwrap_or_default()
            .join("agent-orchestrator")
            .join("config.toml");

        if config_path.exists() {
            let content = std::fs::read_to_string(&config_path)?;
            Ok(toml::from_str(&content)?)
        } else {
            Ok(Config::default())
        }
    }

    pub fn save(&self) -> Result<()> {
        let config_path = dirs::config_dir()
            .unwrap_or_default()
            .join("agent-orchestrator")
            .join("config.toml");
        std::fs::create_dir_all(config_path.parent().unwrap())?;
        std::fs::write(&config_path, toml::to_string_pretty(self)?)?;
        Ok(())
    }
}
