use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::claude::parser::OutputChunk;
use crate::claude::runner::{RunnerEvent, RunnerPayload};
use crate::task::types::Task;

#[derive(Debug, Serialize)]
struct QueueRequest {
    action: String,
    params: AgentParams,
}

#[derive(Debug, Serialize)]
struct AgentParams {
    #[serde(rename = "type")]
    agent_type: String,
    task: String,
}

#[derive(Debug, Deserialize)]
struct QueueResponse {
    command_id: Option<String>,
    status: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct StatusResponse {
    running_count: u32,
    queue_length: u32,
    total_processed: u64,
    total_success: u64,
    total_failed: u64,
    workers: Vec<WorkerStatus>,
    running: Vec<RunningCmd>,
    queued: Vec<QueuedCmd>,
}

#[derive(Debug, Deserialize)]
struct WorkerStatus {
    id: String,
    busy: bool,
    task_count: u64,
}

#[derive(Debug, Deserialize)]
struct RunningCmd {
    id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct QueuedCmd {
    id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct HealthResponse {
    pub healthy: bool,
    pub version: String,
    pub active_workers: u32,
    pub uptime_ms: u64,
    pub container: String,
    pub container_up: bool,
}

pub struct ClaudeFlowRunner {
    base_url: String,
    timeout_secs: u64,
    client: reqwest::Client,
}

impl ClaudeFlowRunner {
    pub fn new(base_url: impl Into<String>, timeout_secs: u64) -> Self {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .expect("reqwest client");
        Self { base_url: base_url.into(), timeout_secs, client }
    }

    pub async fn health(base_url: &str) -> Result<HealthResponse> {
        let resp = reqwest::Client::new()
            .get(format!("{}/api/health", base_url))
            .timeout(std::time::Duration::from_secs(3))
            .send()
            .await
            .context("ClaudeFlow unreachable")?;
        resp.json::<HealthResponse>().await.context("parse health")
    }

    pub async fn fetch_status(base_url: &str) -> Result<StatusResponse> {
        let resp = reqwest::Client::new()
            .get(format!("{}/api/status", base_url))
            .timeout(std::time::Duration::from_secs(3))
            .send()
            .await?;
        resp.json::<StatusResponse>().await.context("parse status")
    }

    pub async fn run(
        &self,
        task: &Task,
        agent_id: Uuid,
        cf_agent_type: &str,
        tx: mpsc::Sender<RunnerEvent>,
    ) -> Result<()> {
        let task_id = task.id;
        let _ = tx.send(RunnerEvent {
            task_id, agent_id,
            payload: RunnerPayload::Started { pid: 0 },
        }).await;

        let prompt = if task.description.is_empty() {
            task.title.clone()
        } else {
            task.description.clone()
        };

        // Queue the task
        let req = QueueRequest {
            action: "spawn".into(),
            params: AgentParams {
                agent_type: cf_agent_type.to_string(),
                task: prompt,
            },
        };

        let queue_resp: QueueResponse = self.client
            .post(format!("{}/api/queue", self.base_url))
            .json(&req)
            .send()
            .await
            .context("ClaudeFlow /api/queue failed")?
            .json()
            .await
            .context("parse queue response")?;

        if let Some(err) = queue_resp.error.filter(|e| !e.is_empty()) {
            anyhow::bail!("ClaudeFlow queue error: {}", err);
        }

        let cmd_id = queue_resp.command_id.unwrap_or_else(|| "unknown".into());

        let _ = tx.send(RunnerEvent {
            task_id, agent_id,
            payload: RunnerPayload::Chunk(OutputChunk::Text(format!(
                "[ClaudeFlow] Spawning {} agent → {}\n", cf_agent_type, cmd_id
            ))),
        }).await;

        // Snapshot total_processed before we start polling so we can detect
        // when OUR task actually ran (and avoid false "done" on an empty queue
        // that was already idle before our submission).
        let initial_total = match Self::fetch_status(&self.base_url).await {
            Ok(s) => s.total_processed,
            Err(_) => 0,
        };

        // Poll /api/status until our command is no longer queued/running AND
        // total_processed increased (meaning at least one task actually ran).
        let deadline = std::time::Instant::now() +
            std::time::Duration::from_secs(self.timeout_secs);
        let mut last_running = u32::MAX;
        let mut last_queued = u32::MAX;
        let mut polls = 0u32;
        let mut ever_seen_running = false;

        loop {
            if std::time::Instant::now() > deadline {
                anyhow::bail!("ClaudeFlow task timed out after {}s", self.timeout_secs);
            }

            tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;

            let status = match Self::fetch_status(&self.base_url).await {
                Ok(s) => s,
                Err(e) => {
                    let _ = tx.send(RunnerEvent {
                        task_id, agent_id,
                        payload: RunnerPayload::Chunk(OutputChunk::Text(
                            format!("[ClaudeFlow] status poll error: {}\n", e)
                        )),
                    }).await;
                    continue;
                }
            };

            polls += 1;

            if status.running_count > 0 || status.queue_length > 0 {
                ever_seen_running = true;
            }

            // Emit status update on change or every 5 polls
            if status.running_count != last_running || status.queue_length != last_queued || polls % 5 == 0 {
                let busy: Vec<&str> = status.workers.iter()
                    .filter(|w| w.busy)
                    .map(|w| w.id.as_str())
                    .collect();
                let busy_str = if busy.is_empty() { "idle".into() } else { busy.join(", ") };
                let _ = tx.send(RunnerEvent {
                    task_id, agent_id,
                    payload: RunnerPayload::Chunk(OutputChunk::Text(format!(
                        "[ClaudeFlow] running:{} queued:{} workers:[{}] total:{}\n",
                        status.running_count, status.queue_length,
                        busy_str, status.total_processed,
                    ))),
                }).await;
                last_running = status.running_count;
                last_queued = status.queue_length;
            }

            // Done only when:
            //  • queue is empty AND nothing running
            //  • AND either we saw it running, OR total_processed actually increased
            let task_was_processed = status.total_processed > initial_total;
            if status.running_count == 0 && status.queue_length == 0
                && (ever_seen_running || task_was_processed)
            {
                let _success = status.total_failed == 0 || status.total_success > 0;
                let _ = tx.send(RunnerEvent {
                    task_id, agent_id,
                    payload: RunnerPayload::Chunk(OutputChunk::Text(format!(
                        "[ClaudeFlow] \u{2713} Completed — success:{} failed:{} total:{}\n",
                        status.total_success, status.total_failed, status.total_processed,
                    ))),
                }).await;
                let _ = tx.send(RunnerEvent {
                    task_id, agent_id,
                    payload: RunnerPayload::Finished { exit_code: 0 },
                }).await;
                return Ok(());
            }
        }
    }
}
