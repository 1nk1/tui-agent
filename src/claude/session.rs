use std::collections::HashMap;
use uuid::Uuid;

use crate::agent::types::TokenUsage;
use crate::task::types::TaskId;

#[derive(Debug, Default, Clone)]
pub struct SessionOutput {
    chunks: Vec<String>,
    tool_calls: Vec<ToolCallRecord>,
    usage: TokenUsage,
    pub exit_code: Option<i32>,
    pub pid: Option<u32>,
    pub last_tool: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ToolCallRecord {
    pub name: String,
    pub input: serde_json::Value,
    pub ts: chrono::DateTime<chrono::Utc>,
}

impl SessionOutput {
    pub fn push_text(&mut self, text: &str) {
        self.chunks.push(text.to_string());
    }

    pub fn push_tool_call(&mut self, name: String, input: serde_json::Value) {
        self.last_tool = Some(name.clone());
        self.tool_calls.push(ToolCallRecord {
            name,
            input,
            ts: chrono::Utc::now(),
        });
    }

    pub fn add_usage(&mut self, usage: &TokenUsage) {
        self.usage.add(usage);
    }

    pub fn full_text(&self) -> String {
        self.chunks.join("")
    }

    pub fn usage(&self) -> &TokenUsage {
        &self.usage
    }

    pub fn tool_calls(&self) -> &[ToolCallRecord] {
        &self.tool_calls
    }
}

/// Active task sessions: task_id → accumulated output
pub struct SessionManager {
    sessions: HashMap<TaskId, SessionOutput>,
    agent_map: HashMap<TaskId, Uuid>,
    /// Last 20 finished sessions (kept for TUI display after completion)
    finished: std::collections::VecDeque<(TaskId, SessionOutput)>,
}

impl SessionManager {
    pub fn new() -> Self {
        Self {
            sessions: HashMap::new(),
            agent_map: HashMap::new(),
            finished: std::collections::VecDeque::with_capacity(20),
        }
    }

    pub fn start(&mut self, task_id: TaskId, agent_id: Uuid) {
        self.sessions.insert(task_id, SessionOutput::default());
        self.agent_map.insert(task_id, agent_id);
    }

    pub fn finish(&mut self, task_id: TaskId) -> Option<SessionOutput> {
        self.agent_map.remove(&task_id);
        let session = self.sessions.remove(&task_id)?;
        // Keep a copy for display
        if self.finished.len() >= 20 {
            self.finished.pop_front();
        }
        self.finished.push_back((task_id, session.clone()));
        Some(session)
    }

    pub fn get(&self, task_id: TaskId) -> Option<&SessionOutput> {
        self.sessions.get(&task_id)
            .or_else(|| self.finished.iter().find(|(id, _)| *id == task_id).map(|(_, s)| s))
    }

    pub fn get_mut(&mut self, task_id: TaskId) -> Option<&mut SessionOutput> {
        self.sessions.get_mut(&task_id)
    }

    pub fn agent_for_task(&self, task_id: TaskId) -> Option<Uuid> {
        self.agent_map.get(&task_id).copied()
    }

    pub fn active_task_ids(&self) -> Vec<TaskId> {
        self.sessions.keys().copied().collect()
    }

    /// Most recently finished task id (for auto-display after completion)
    pub fn last_finished_id(&self) -> Option<TaskId> {
        self.finished.back().map(|(id, _)| *id)
    }
}
