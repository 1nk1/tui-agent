use anyhow::{Context, Result};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::claude::parser::OutputChunk;
use crate::claude::runner::{RunnerEvent, RunnerPayload};
use crate::task::types::Task;

pub struct ForgeRunner {
    binary: String,
    timeout_secs: u64,
}

impl ForgeRunner {
    pub fn new(binary: impl Into<String>, timeout_secs: u64) -> Self {
        Self {
            binary: binary.into(),
            timeout_secs,
        }
    }

    pub async fn run(
        &self,
        task: &Task,
        agent_id: Uuid,
        forge_agent: &str,
        tx: mpsc::Sender<RunnerEvent>,
    ) -> Result<()> {
        let task_id = task.id;
        let prompt = if task.description.is_empty() {
            task.title.clone()
        } else {
            task.description.clone()
        };

        let working_dir = task.context.working_dir
            .clone()
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_default();

        let mut child = Command::new(&self.binary)
            .arg("--agent")
            .arg(forge_agent)
            .arg("-p")
            .arg(&prompt)
            .current_dir(&working_dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .context("Failed to spawn forge binary — is it installed and in PATH?")?;

        let pid = child.id().unwrap_or(0);
        let _ = tx.send(RunnerEvent { task_id, agent_id, payload: RunnerPayload::Started { pid } }).await;

        let stdout = child.stdout.take().expect("stdout captured");
        let stderr = child.stderr.take().expect("stderr captured");

        let tx_out = tx.clone();
        let stdout_task = tokio::spawn(async move {
            let reader = BufReader::new(stdout);
            let mut lines = reader.lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if !line.trim().is_empty() {
                    let _ = tx_out.send(RunnerEvent {
                        task_id,
                        agent_id,
                        payload: RunnerPayload::Chunk(OutputChunk::Text(format!("{}\n", line))),
                    }).await;
                }
            }
        });

        let tx_err = tx.clone();
        let stderr_task = tokio::spawn(async move {
            let reader = BufReader::new(stderr);
            let mut lines = reader.lines();
            let mut buf = String::new();
            while let Ok(Some(line)) = lines.next_line().await {
                buf.push_str(&line);
                buf.push('\n');
            }
            if !buf.is_empty() {
                tracing::warn!("forge stderr: {}", buf);
                let _ = tx_err.send(RunnerEvent {
                    task_id,
                    agent_id,
                    payload: RunnerPayload::Chunk(OutputChunk::Text(format!("[stderr] {}", buf))),
                }).await;
            }
        });

        let timeout = tokio::time::Duration::from_secs(self.timeout_secs);
        let exit_status = match tokio::time::timeout(timeout, child.wait()).await {
            Ok(Ok(status)) => status,
            Ok(Err(e)) => {
                stdout_task.abort();
                stderr_task.abort();
                return Err(e).context("failed to wait for forge process");
            }
            Err(_elapsed) => {
                let _ = child.kill().await;
                stdout_task.abort();
                stderr_task.abort();
                anyhow::bail!(
                    "forge process timed out after {}s",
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
}
