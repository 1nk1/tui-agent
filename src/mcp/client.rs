use anyhow::{bail, Context, Result};
use futures::StreamExt;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{mpsc, oneshot, Mutex};

use super::protocol::*;

static REQUEST_COUNTER: AtomicU64 = AtomicU64::new(1);

fn next_id() -> u64 {
    REQUEST_COUNTER.fetch_add(1, Ordering::Relaxed)
}

type PendingMap = Arc<Mutex<HashMap<u64, oneshot::Sender<JsonRpcResponse>>>>;

pub struct McpClient {
    name: String,
    tools: Vec<McpTool>,
    tx: mpsc::Sender<String>,
    pending: PendingMap,
}

impl McpClient {
    /// Connect to a MCP server started via `command args...` (stdio transport).
    pub async fn connect_stdio(
        name: impl Into<String>,
        command: &str,
        args: &[&str],
    ) -> Result<(Self, Child)> {
        let name = name.into();

        let mut child = Command::new(command)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;

        let mut stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();

        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let pending_clone = pending.clone();

        // Reader task: dispatch incoming responses
        tokio::spawn(async move {
            let reader = BufReader::new(stdout);
            let mut lines = reader.lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Ok(resp) = serde_json::from_str::<JsonRpcResponse>(&line) {
                    if let Some(id) = resp.id {
                        let mut map = pending_clone.lock().await;
                        if let Some(tx) = map.remove(&id) {
                            let _ = tx.send(resp);
                        }
                    }
                }
            }
        });

        let (write_tx, mut write_rx) = mpsc::channel::<String>(64);

        // Writer task
        tokio::spawn(async move {
            while let Some(msg) = write_rx.recv().await {
                let _ = stdin.write_all(msg.as_bytes()).await;
                let _ = stdin.write_all(b"\n").await;
            }
        });

        let mut client = Self {
            name: name.clone(),
            tools: vec![],
            tx: write_tx,
            pending,
        };

        // Initialize
        client.initialize().await?;
        client.tools = client.list_tools().await?;

        tracing::info!("MCP server '{}' connected, {} tools", name, client.tools.len());

        Ok((client, child))
    }

    async fn request(&self, method: &str, params: Option<Value>) -> Result<Value> {
        let id = next_id();
        let req = JsonRpcRequest::new(id, method, params);
        let msg = serde_json::to_string(&req)?;

        let (resp_tx, resp_rx) = oneshot::channel();
        {
            let mut map = self.pending.lock().await;
            map.insert(id, resp_tx);
        }

        self.tx.send(msg).await.map_err(|_| anyhow::anyhow!("MCP write channel closed"))?;

        let resp = tokio::time::timeout(
            tokio::time::Duration::from_secs(30),
            resp_rx,
        ).await
            .map_err(|_| anyhow::anyhow!("MCP request timed out"))?
            .map_err(|_| anyhow::anyhow!("MCP response channel dropped"))?;

        if let Some(err) = resp.error {
            bail!("{}", err);
        }

        Ok(resp.result.unwrap_or(Value::Null))
    }

    async fn initialize(&self) -> Result<()> {
        self.request("initialize", Some(json!({
            "protocolVersion": "2024-11-05",
            "clientInfo": {
                "name": "agent-orchestrator",
                "version": env!("CARGO_PKG_VERSION")
            },
            "capabilities": {}
        }))).await?;

        // Send initialized notification
        let notif = JsonRpcRequest::notification("notifications/initialized", None);
        self.tx.send(serde_json::to_string(&notif)?).await.ok();

        Ok(())
    }

    pub async fn list_tools(&self) -> Result<Vec<McpTool>> {
        let result = self.request("tools/list", None).await?;
        let parsed: ListToolsResult = serde_json::from_value(result)?;
        Ok(parsed.tools)
    }

    pub async fn call_tool(&self, name: &str, arguments: Value) -> Result<CallToolResult> {
        let result = self.request("tools/call", Some(json!({
            "name": name,
            "arguments": arguments,
        }))).await?;
        Ok(serde_json::from_value(result)?)
    }

    /// Connect to an MCP server via HTTP SSE transport (e.g. claude-flow, sequential-thinking).
    ///
    /// Protocol:
    ///   1. GET /sse  → SSE stream; first event `event: endpoint\ndata: /messages?sessionId=X`
    ///   2. Client POSTs JSON-RPC to that endpoint; responses arrive as SSE `message` events.
    pub async fn connect_sse(name: impl Into<String>, sse_url: &str) -> Result<Self> {
        let name = name.into();
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()?;

        let resp = http
            .get(sse_url)
            .header("Accept", "text/event-stream")
            .header("Cache-Control", "no-cache")
            .send()
            .await
            .context("SSE connect failed")?;

        if !resp.status().is_success() {
            bail!("SSE server {} returned {}", sse_url, resp.status());
        }

        // Parse SSE base URL for building the POST endpoint
        let parsed = reqwest::Url::parse(sse_url)?;
        let base_url = format!(
            "{}://{}{}",
            parsed.scheme(),
            parsed.host_str().unwrap_or("localhost"),
            parsed.port().map(|p| format!(":{}", p)).unwrap_or_default(),
        );

        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let pending_rx = pending.clone();

        // Channels: write_tx → POST writer task
        let (write_tx, mut write_rx) = mpsc::channel::<String>(64);

        // Read the SSE byte stream; find the `endpoint` event first
        let mut byte_stream = resp.bytes_stream();
        let mut line_buf = String::new();
        let mut ev_type = String::new();
        let mut ev_data = String::new();
        let mut msg_url: Option<String> = None;

        'init: while let Some(chunk) = byte_stream.next().await {
            let chunk = chunk.context("SSE stream error")?;
            line_buf.push_str(&String::from_utf8_lossy(&chunk));

            while let Some(nl) = line_buf.find('\n') {
                let line = line_buf[..nl].trim_end_matches('\r').to_string();
                line_buf = line_buf[nl + 1..].to_string();

                if line.is_empty() {
                    if ev_type == "endpoint" || ev_type == "session" {
                        let path = ev_data.trim().to_string();
                        msg_url = Some(if path.starts_with("http") {
                            path
                        } else {
                            format!("{}{}", base_url, path)
                        });
                        break 'init;
                    }
                    ev_type.clear();
                    ev_data.clear();
                } else if let Some(v) = line.strip_prefix("event:") {
                    ev_type = v.trim().to_string();
                } else if let Some(v) = line.strip_prefix("data:") {
                    ev_data = v.trim().to_string();
                }
            }
        }

        let msg_url = msg_url.ok_or_else(|| {
            anyhow::anyhow!("SSE server '{}' did not send endpoint event", name)
        })?;

        // Spawn SSE reader: continues the stream, dispatches JSON-RPC responses
        let remaining_buf = line_buf;
        tokio::spawn(async move {
            let mut buf = remaining_buf;
            let mut et = String::new();
            let mut ed = String::new();

            while let Some(chunk) = byte_stream.next().await {
                let Ok(chunk) = chunk else { break };
                buf.push_str(&String::from_utf8_lossy(&chunk));

                while let Some(nl) = buf.find('\n') {
                    let line = buf[..nl].trim_end_matches('\r').to_string();
                    buf = buf[nl + 1..].to_string();

                    if line.is_empty() {
                        if (et == "message" || et.is_empty()) && !ed.is_empty() {
                            if let Ok(resp) = serde_json::from_str::<JsonRpcResponse>(&ed) {
                                if let Some(id) = resp.id {
                                    let mut map = pending_rx.lock().await;
                                    if let Some(tx) = map.remove(&id) {
                                        let _ = tx.send(resp);
                                    }
                                }
                            }
                        }
                        et.clear();
                        ed.clear();
                    } else if let Some(v) = line.strip_prefix("event:") {
                        et = v.trim().to_string();
                    } else if let Some(v) = line.strip_prefix("data:") {
                        ed = v.trim().to_string();
                    }
                }
            }
        });

        // Spawn POST writer: sends JSON-RPC requests to the message endpoint
        let post_http = http.clone();
        let post_url = msg_url.clone();
        tokio::spawn(async move {
            while let Some(body) = write_rx.recv().await {
                let _ = post_http
                    .post(&post_url)
                    .header("Content-Type", "application/json")
                    .body(body)
                    .send()
                    .await;
            }
        });

        let mut client = Self {
            name: name.clone(),
            tools: vec![],
            tx: write_tx,
            pending,
        };

        client.initialize().await?;
        client.tools = client.list_tools().await?;

        tracing::info!("MCP SSE '{}' connected → {} tools", name, client.tools.len());
        Ok(client)
    }

    pub fn tools(&self) -> &[McpTool] {
        &self.tools
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}
