use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AgentKind {
    CoderAgent,
    BuildAgent,
    TestEngineer,
    CodeReviewer,
    DocWriter,
    BugProphet,
    ContextScout,
    QAArchitect,
    KnowledgeKeeper,
    // Forge built-in agents
    ForgeAgent,
    SageAgent,
    MuseAgent,
    // ClaudeFlow remote agents (via HTTP/gRPC at localhost:8811)
    ClaudeFlowArchitect,
    ClaudeFlowCoder,
    ClaudeFlowResearcher,
    // BMAD-METHOD agent personas
    BmadAnalyst,    // Mary — Business Analyst
    BmadPm,         // John — Product Manager
    BmadUx,         // Sally — UX Designer
    BmadArchitect,  // Winston — System Architect
    BmadDev,        // Amelia — Senior Engineer
    BmadWriter,     // Paige — Technical Writer
    Custom(String),
}

impl AgentKind {
    pub fn display_name(&self) -> &str {
        match self {
            Self::CoderAgent => "CoderAgent",
            Self::BuildAgent => "BuildAgent",
            Self::TestEngineer => "TestEngineer",
            Self::CodeReviewer => "CodeReviewer",
            Self::DocWriter => "DocWriter",
            Self::BugProphet => "BugProphet",
            Self::ContextScout => "ContextScout",
            Self::QAArchitect => "QAArchitect",
            Self::KnowledgeKeeper => "KnowledgeKeeper",
            Self::ForgeAgent => "Forge",
            Self::SageAgent => "Sage",
            Self::MuseAgent => "Muse",
            Self::ClaudeFlowArchitect => "CF:Architect",
            Self::ClaudeFlowCoder => "CF:Coder",
            Self::ClaudeFlowResearcher => "CF:Researcher",
            Self::BmadAnalyst => "BMAD:Mary",
            Self::BmadPm => "BMAD:John",
            Self::BmadUx => "BMAD:Sally",
            Self::BmadArchitect => "BMAD:Winston",
            Self::BmadDev => "BMAD:Amelia",
            Self::BmadWriter => "BMAD:Paige",
            Self::Custom(name) => name,
        }
    }

    pub fn is_forge_agent(&self) -> bool {
        matches!(self, Self::ForgeAgent | Self::SageAgent | Self::MuseAgent)
    }

    pub fn is_claude_flow_agent(&self) -> bool {
        matches!(self, Self::ClaudeFlowArchitect | Self::ClaudeFlowCoder | Self::ClaudeFlowResearcher)
    }

    pub fn claude_flow_agent_type(&self) -> &str {
        match self {
            Self::ClaudeFlowArchitect => "Architect",
            Self::ClaudeFlowCoder => "Coder",
            Self::ClaudeFlowResearcher => "Researcher",
            _ => "Architect",
        }
    }

    pub fn forge_agent_id(&self) -> &str {
        match self {
            Self::ForgeAgent => "forge",
            Self::SageAgent => "sage",
            Self::MuseAgent => "muse",
            _ => "forge",
        }
    }

    pub fn icon(&self) -> &str {
        match self {
            Self::CoderAgent => "󰌠",
            Self::BuildAgent => "󰑮",
            Self::TestEngineer => "󰙨",
            Self::CodeReviewer => "󰈈",
            Self::DocWriter => "󱞁",
            Self::BugProphet => "󰍉",
            Self::ContextScout => "󰍞",
            Self::QAArchitect => "󰙨",
            Self::KnowledgeKeeper => "󰓾",
            Self::ForgeAgent => "󰚩",
            Self::SageAgent => "󰍞",
            Self::MuseAgent => "󱞁",
            Self::ClaudeFlowArchitect => "󰒕",
            Self::ClaudeFlowCoder => "󰌠",
            Self::ClaudeFlowResearcher => "󰍉",
            Self::BmadAnalyst | Self::BmadPm | Self::BmadUx |
            Self::BmadArchitect | Self::BmadDev | Self::BmadWriter => "󰚩",
            Self::Custom(_) => "󰚩",
        }
    }
}

impl std::fmt::Display for AgentKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.display_name())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AgentStatus {
    Idle,
    Running { task_id: Uuid, started_at: DateTime<Utc> },
    Paused,
    Error(String),
}

impl AgentStatus {
    pub fn is_available(&self) -> bool {
        matches!(self, Self::Idle)
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Idle => "idle",
            Self::Running { .. } => "running",
            Self::Paused => "paused",
            Self::Error(_) => "error",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentCapabilities {
    pub can_write_files: bool,
    pub can_run_commands: bool,
    pub mcp_servers: Vec<String>,
    pub skills: Vec<String>,
    pub max_context_tokens: usize,
}

impl Default for AgentCapabilities {
    fn default() -> Self {
        Self {
            can_write_files: true,
            can_run_commands: false,
            mcp_servers: vec![],
            skills: vec![],
            max_context_tokens: 200_000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentDefinition {
    pub kind: AgentKind,
    pub system_prompt: String,
    pub model: Option<String>,
    pub capabilities: AgentCapabilities,
    pub temperature: Option<f32>,
}

#[derive(Debug, Clone)]
pub struct AgentInstance {
    pub id: Uuid,
    pub definition: AgentDefinition,
    pub status: AgentStatus,
    pub tasks_completed: usize,
    pub tasks_failed: usize,
    pub created_at: DateTime<Utc>,
    pub last_active: Option<DateTime<Utc>>,
    pub token_usage: TokenUsage,
}

#[derive(Debug, Clone, Default)]
pub struct TokenUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
}

impl TokenUsage {
    pub fn add(&mut self, other: &TokenUsage) {
        self.input_tokens += other.input_tokens;
        self.output_tokens += other.output_tokens;
        self.cache_read_tokens += other.cache_read_tokens;
        self.cache_write_tokens += other.cache_write_tokens;
    }

    pub fn estimated_cost_usd(&self) -> f64 {
        // Claude Sonnet 4.6 pricing (approximate)
        let input_cost = self.input_tokens as f64 * 3.0 / 1_000_000.0;
        let output_cost = self.output_tokens as f64 * 15.0 / 1_000_000.0;
        let cache_write_cost = self.cache_write_tokens as f64 * 3.75 / 1_000_000.0;
        let cache_read_cost = self.cache_read_tokens as f64 * 0.30 / 1_000_000.0;
        input_cost + output_cost + cache_write_cost + cache_read_cost
    }
}

impl AgentInstance {
    pub fn new(definition: AgentDefinition) -> Self {
        Self {
            id: Uuid::new_v4(),
            definition,
            status: AgentStatus::Idle,
            tasks_completed: 0,
            tasks_failed: 0,
            created_at: Utc::now(),
            last_active: None,
            token_usage: TokenUsage::default(),
        }
    }

    pub fn kind(&self) -> &AgentKind {
        &self.definition.kind
    }

    pub fn name(&self) -> &str {
        self.definition.kind.display_name()
    }
}
