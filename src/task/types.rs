use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::agent::types::AgentKind;

pub type TaskId = Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Priority {
    Low = 0,
    Normal = 1,
    High = 2,
    Critical = 3,
}

impl std::fmt::Display for Priority {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Low => write!(f, "low"),
            Self::Normal => write!(f, "normal"),
            Self::High => write!(f, "high"),
            Self::Critical => write!(f, "critical"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskStatus {
    Pending,
    Queued,
    Running { agent_id: Uuid, started_at: DateTime<Utc> },
    Completed { finished_at: DateTime<Utc> },
    Failed { reason: String, finished_at: DateTime<Utc> },
    Cancelled,
}

impl TaskStatus {
    pub fn label(&self) -> &str {
        match self {
            Self::Pending => "pending",
            Self::Queued => "queued",
            Self::Running { .. } => "running",
            Self::Completed { .. } => "done",
            Self::Failed { .. } => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Completed { .. } | Self::Failed { .. } | Self::Cancelled)
    }

    pub fn is_active(&self) -> bool {
        matches!(self, Self::Running { .. })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: TaskId,
    pub title: String,
    pub description: String,
    pub agent_kind: AgentKind,
    pub priority: Priority,
    pub status: TaskStatus,
    pub created_at: DateTime<Utc>,
    pub context: TaskContext,
    pub dependencies: Vec<TaskId>,
    pub output: Option<String>,
    pub workspace: Option<std::path::PathBuf>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TaskContext {
    pub working_dir: Option<std::path::PathBuf>,
    pub files: Vec<std::path::PathBuf>,
    pub env_vars: std::collections::HashMap<String, String>,
    pub extra_prompt: Option<String>,
    pub skill: Option<String>,
}

impl Task {
    pub fn new(title: impl Into<String>, description: impl Into<String>, agent_kind: AgentKind) -> Self {
        Self {
            id: Uuid::new_v4(),
            title: title.into(),
            description: description.into(),
            agent_kind,
            priority: Priority::Normal,
            status: TaskStatus::Pending,
            created_at: Utc::now(),
            context: TaskContext::default(),
            dependencies: vec![],
            output: None,
            workspace: None,
        }
    }

    pub fn with_priority(mut self, priority: Priority) -> Self {
        self.priority = priority;
        self
    }

    pub fn with_context(mut self, context: TaskContext) -> Self {
        self.context = context;
        self
    }

    pub fn with_deps(mut self, deps: Vec<TaskId>) -> Self {
        self.dependencies = deps;
        self
    }

    pub fn elapsed_secs(&self) -> Option<i64> {
        if let TaskStatus::Running { started_at, .. } = &self.status {
            Some((Utc::now() - *started_at).num_seconds())
        } else {
            None
        }
    }
}
