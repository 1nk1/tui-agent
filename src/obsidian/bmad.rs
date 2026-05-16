use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StoryStatus {
    Draft,
    Ready,
    InProgress,
    Done,
    Blocked,
}

impl StoryStatus {
    fn from_str(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "draft" => Self::Draft,
            "ready" | "approved" => Self::Ready,
            "in-progress" | "in_progress" | "wip" => Self::InProgress,
            "done" | "completed" => Self::Done,
            "blocked" => Self::Blocked,
            _ => Self::Draft,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BmadTask {
    pub id: String,
    pub description: String,
    pub agent: Option<String>,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BmadStory {
    pub id: String,
    pub title: String,
    pub status: StoryStatus,
    pub epic: Option<String>,
    pub description: String,
    pub acceptance_criteria: Vec<String>,
    pub tasks: Vec<BmadTask>,
    pub file_path: std::path::PathBuf,
}

impl BmadStory {
    pub fn load(path: &Path) -> Result<Self> {
        let content = std::fs::read_to_string(path)?;
        Self::parse(path, &content)
    }

    fn parse(path: &Path, content: &str) -> Result<Self> {
        let mut title = String::new();
        let mut status = StoryStatus::Draft;
        let mut epic = None;
        let mut description = String::new();
        let mut acceptance_criteria = Vec::new();
        let mut tasks = Vec::new();
        let mut in_ac = false;
        let mut in_tasks = false;
        let mut in_desc = false;
        let mut id = path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown")
            .to_string();

        for line in content.lines() {
            let trimmed = line.trim();

            // Frontmatter / YAML-like headers
            if trimmed.starts_with("# ") && title.is_empty() {
                title = trimmed[2..].trim().to_string();
                continue;
            }
            if let Some(v) = trimmed.strip_prefix("status:") {
                status = StoryStatus::from_str(v.trim());
                continue;
            }
            if let Some(v) = trimmed.strip_prefix("epic:") {
                epic = Some(v.trim().to_string());
                continue;
            }
            if let Some(v) = trimmed.strip_prefix("id:") {
                id = v.trim().to_string();
                continue;
            }

            // Sections
            if trimmed == "## Description" || trimmed == "## Overview" {
                in_desc = true; in_ac = false; in_tasks = false;
                continue;
            }
            if trimmed == "## Acceptance Criteria" || trimmed == "## AC" {
                in_ac = true; in_desc = false; in_tasks = false;
                continue;
            }
            if trimmed == "## Tasks" || trimmed == "## Dev Tasks" {
                in_tasks = true; in_ac = false; in_desc = false;
                continue;
            }
            if trimmed.starts_with("## ") {
                in_ac = false; in_tasks = false; in_desc = false;
                continue;
            }

            // Content
            if in_ac {
                if let Some(ac) = trimmed.strip_prefix("- ").or(trimmed.strip_prefix("* ")) {
                    acceptance_criteria.push(ac.to_string());
                }
            } else if in_tasks {
                if trimmed.starts_with("- [ ] ") || trimmed.starts_with("- [x] ") {
                    let done = trimmed.starts_with("- [x]");
                    let rest = &trimmed[6..];
                    // Parse "- [ ] [AgentName] task description"
                    let (agent, description) = if rest.starts_with('[') {
                        if let Some(end) = rest.find(']') {
                            let agent = rest[1..end].trim().to_string();
                            let desc = rest[end+1..].trim().to_string();
                            (Some(agent), desc)
                        } else {
                            (None, rest.to_string())
                        }
                    } else {
                        (None, rest.to_string())
                    };
                    tasks.push(BmadTask {
                        id: format!("{}-task-{}", id, tasks.len() + 1),
                        description,
                        agent,
                        done,
                    });
                }
            } else if in_desc && !trimmed.is_empty() {
                if !description.is_empty() { description.push('\n'); }
                description.push_str(trimmed);
            }
        }

        Ok(Self {
            id,
            title,
            status,
            epic,
            description,
            acceptance_criteria,
            tasks,
            file_path: path.to_path_buf(),
        })
    }

    pub fn pending_tasks(&self) -> Vec<&BmadTask> {
        self.tasks.iter().filter(|t| !t.done).collect()
    }

    pub fn completion_pct(&self) -> u8 {
        if self.tasks.is_empty() { return 100; }
        let done = self.tasks.iter().filter(|t| t.done).count();
        ((done as f32 / self.tasks.len() as f32) * 100.0) as u8
    }
}
