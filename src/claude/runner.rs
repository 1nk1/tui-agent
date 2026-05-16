use anyhow::{Context, Result};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::agent::types::AgentDefinition;
use crate::task::types::{Task, TaskId};
use super::parser::{OutputChunk, StreamParser};

#[derive(Debug, Clone)]
pub struct RunnerEvent {
    pub task_id: TaskId,
    pub agent_id: Uuid,
    pub payload: RunnerPayload,
}

#[derive(Debug, Clone)]
pub enum RunnerPayload {
    Chunk(OutputChunk),
    Started { pid: u32 },
    Finished { exit_code: i32 },
    Error(String),
}

pub struct ClaudeRunner {
    binary: String,
    default_model: String,
    timeout_secs: u64,
}

impl ClaudeRunner {
    pub fn new(binary: impl Into<String>, default_model: impl Into<String>, timeout_secs: u64) -> Self {
        Self {
            binary: binary.into(),
            default_model: default_model.into(),
            timeout_secs,
        }
    }

    /// Spawn a claude subprocess for the given task. Streams events to `tx`.
    pub async fn run(
        &self,
        task: &Task,
        agent: &AgentDefinition,
        agent_id: Uuid,
        tx: mpsc::Sender<RunnerEvent>,
    ) -> Result<()> {
        let model = agent.model.as_deref().unwrap_or(&self.default_model).to_string();
        let prompt = self.build_prompt(task, agent);
        let working_dir = task.context.working_dir
            .clone()
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_default();

        let mut cmd = Command::new(&self.binary);
        cmd.arg("--print")
            .arg(&prompt)
            .arg("--model")
            .arg(&model)
            .arg("--output-format")
            .arg("stream-json")
            .arg("--verbose")
            .arg("--system-prompt")
            .arg(&agent.system_prompt)
            .arg("--dangerously-skip-permissions")
            .current_dir(&working_dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        if let Some(temp) = agent.temperature {
            cmd.env("CLAUDE_TEMPERATURE", temp.to_string());
        }

        for (k, v) in &task.context.env_vars {
            cmd.env(k, v);
        }

        let mut child = cmd.spawn()
            .context("Failed to spawn claude binary — is it installed and in PATH?")?;

        let pid = child.id().unwrap_or(0);
        let task_id = task.id;

        let _ = tx.send(RunnerEvent {
            task_id,
            agent_id,
            payload: RunnerPayload::Started { pid },
        }).await;

        let stdout = child.stdout.take().expect("stdout captured");
        let stderr = child.stderr.take().expect("stderr captured");

        let tx_out = tx.clone();
        let mut parser = StreamParser::new();

        let stdout_task = tokio::spawn(async move {
            let reader = BufReader::new(stdout);
            let mut lines = reader.lines();
            while let Ok(Some(line)) = lines.next_line().await {
                for chunk in parser.feed_line(&line) {
                    let _ = tx_out.send(RunnerEvent {
                        task_id,
                        agent_id,
                        payload: RunnerPayload::Chunk(chunk),
                    }).await;
                }
            }
        });

        let tx_err = tx.clone();
        let stderr_task = tokio::spawn(async move {
            let reader = BufReader::new(stderr);
            let mut lines = reader.lines();
            let mut err_buf = String::new();
            while let Ok(Some(line)) = lines.next_line().await {
                err_buf.push_str(&line);
                err_buf.push('\n');
            }
            if !err_buf.is_empty() {
                tracing::warn!("claude stderr: {}", err_buf);
                let _ = tx_err.send(RunnerEvent {
                    task_id,
                    agent_id,
                    payload: RunnerPayload::Chunk(OutputChunk::Text(format!("[stderr] {}", err_buf))),
                }).await;
            }
        });

        let timeout = tokio::time::Duration::from_secs(self.timeout_secs);
        let exit_status = match tokio::time::timeout(timeout, child.wait()).await {
            Ok(Ok(status)) => status,
            Ok(Err(e)) => {
                stdout_task.abort();
                stderr_task.abort();
                return Err(e).context("failed to wait for claude process");
            }
            Err(_elapsed) => {
                // Kill child explicitly before aborting reader tasks
                let _ = child.kill().await;
                stdout_task.abort();
                stderr_task.abort();
                anyhow::bail!(
                    "claude process timed out after {}s — try a shorter task or increase timeout_secs in config",
                    self.timeout_secs
                );
            }
        };

        let _ = tokio::join!(stdout_task, stderr_task);

        let exit_code = exit_status.code().unwrap_or(-1);
        let _ = tx.send(RunnerEvent {
            task_id,
            agent_id,
            payload: RunnerPayload::Finished { exit_code },
        }).await;

        Ok(())
    }

    fn build_prompt(&self, task: &Task, _agent: &AgentDefinition) -> String {
        let mut parts = Vec::new();

        if !task.description.is_empty() {
            parts.push(task.description.clone());
        }

        if let Some(extra) = &task.context.extra_prompt {
            parts.push(extra.clone());
        }

        if !task.context.files.is_empty() {
            let file_list = task.context.files
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            parts.push(format!("Relevant files: {}", file_list));
        }

        if let Some(skill) = &task.context.skill {
            parts.push(format!("Use skill: {}", skill));
        }

        parts.join("\n\n")
    }
}
