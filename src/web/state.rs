use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::app::App;

/// Full serializable snapshot of the orchestrator state.
/// Sent to web clients on connect and on every change.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateSnapshot {
    pub agents: Vec<AgentSnap>,
    pub pending: Vec<TaskSnap>,
    pub running: Vec<TaskSnap>,
    pub done: Vec<TaskSnap>,
    pub mcp_servers: Vec<McpSnap>,
    pub skills_count: usize,
    pub log_tail: Vec<String>,
    pub total_cost_usd: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentSnap {
    pub id: Uuid,
    pub kind: String,
    pub status: String,
    pub tasks_completed: usize,
    pub tasks_failed: usize,
    pub output_tokens: u64,
    pub cost_usd: f64,
    pub active_task_id: Option<Uuid>,
    pub active_seconds: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskSnap {
    pub id: Uuid,
    pub title: String,
    pub agent: String,
    pub priority: String,
    pub status: String,
    pub elapsed_secs: Option<i64>,
    pub output_tokens: u64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpSnap {
    pub name: String,
    pub connected: bool,
    pub tools_count: usize,
    pub error: Option<String>,
}

impl StateSnapshot {
    pub fn from_app(app: &App) -> Self {
        let agents: Vec<AgentSnap> = app.agent_pool.sorted_by_kind().iter().map(|a| {
            let (active_task_id, active_seconds) = match &a.status {
                crate::agent::AgentStatus::Running { task_id, started_at } => (
                    Some(*task_id),
                    Some((Utc::now() - *started_at).num_seconds()),
                ),
                _ => (None, None),
            };
            AgentSnap {
                id: a.id,
                kind: a.kind().display_name().to_string(),
                status: a.status.label().to_string(),
                tasks_completed: a.tasks_completed,
                tasks_failed: a.tasks_failed,
                output_tokens: a.token_usage.output_tokens,
                cost_usd: a.token_usage.estimated_cost_usd(),
                active_task_id,
                active_seconds,
            }
        }).collect();

        let pending: Vec<TaskSnap> = app.task_queue.pending_tasks().iter().map(|t| TaskSnap {
            id: t.id,
            title: t.title.clone(),
            agent: format!("{}", t.agent_kind),
            priority: t.priority.to_string(),
            status: "pending".into(),
            elapsed_secs: None,
            output_tokens: 0,
            created_at: t.created_at,
        }).collect();

        let running: Vec<TaskSnap> = app.active_tasks.values().map(|t| {
            let tokens = app.session_mgr.get(t.id)
                .map(|s| s.usage().output_tokens)
                .unwrap_or(0);
            let elapsed = match &t.status {
                crate::task::TaskStatus::Running { started_at, .. } => {
                    Some((Utc::now() - *started_at).num_seconds())
                }
                _ => None,
            };
            TaskSnap {
                id: t.id,
                title: t.title.clone(),
                agent: format!("{}", t.agent_kind),
                priority: t.priority.to_string(),
                status: "running".into(),
                elapsed_secs: elapsed,
                output_tokens: tokens,
                created_at: t.created_at,
            }
        }).collect();

        let done: Vec<TaskSnap> = app.done_tasks.iter().rev().take(50).map(|t| TaskSnap {
            id: t.id,
            title: t.title.clone(),
            agent: format!("{}", t.agent_kind),
            priority: t.priority.to_string(),
            status: t.status.label().to_string(),
            elapsed_secs: None,
            output_tokens: 0,
            created_at: t.created_at,
        }).collect();

        let mcp_servers: Vec<McpSnap> = app.mcp_registry.states().map(|s| McpSnap {
            name: s.config.name.clone(),
            connected: s.connected,
            tools_count: s.tools.len(),
            error: s.error.clone(),
        }).collect();

        let log_tail: Vec<String> = app.log_buffer.iter().rev().take(100).cloned().collect();

        Self {
            agents,
            pending,
            running,
            done,
            mcp_servers,
            skills_count: app.skill_registry.count(),
            log_tail,
            total_cost_usd: app.agent_pool.total_cost_usd(),
        }
    }
}

/// Incremental WebSocket event sent on state changes
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WsEvent {
    /// Full state (on connect)
    StateSync(StateSnapshot),
    /// Single log line appended
    LogLine { line: String },
    /// Task output chunk
    OutputChunk { task_id: Uuid, text: String },
    /// Agent status changed
    AgentUpdate(AgentSnap),
    /// Task moved to different column
    TaskUpdate(TaskSnap),
    /// Task completed or failed
    TaskDone(TaskSnap),
    /// New task created
    TaskCreated(TaskSnap),
    /// MCP server status changed
    McpUpdate(McpSnap),
}
