use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

use super::client::McpClient;
use super::protocol::McpTool;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct McpServerConfig {
    pub name: String,
    /// stdio transport: binary to spawn
    pub command: String,
    pub args: Vec<String>,
    /// SSE transport: HTTP URL (e.g. "http://localhost:3000/sse"). Overrides command.
    pub url: Option<String>,
    pub auto_connect: bool,
}

#[derive(Debug)]
pub struct McpServerState {
    pub config: McpServerConfig,
    pub connected: bool,
    pub tools: Vec<McpTool>,
    pub error: Option<String>,
}

pub struct McpRegistry {
    configs: Vec<McpServerConfig>,
    connected: HashMap<String, McpClient>,
    states: HashMap<String, McpServerState>,
}

impl McpRegistry {
    pub fn new() -> Self {
        Self {
            configs: Vec::new(),
            connected: HashMap::new(),
            states: HashMap::new(),
        }
    }

    pub fn load_from_claude_config(mcp_path: &Path) -> Result<Vec<McpServerConfig>> {
        if !mcp_path.exists() {
            return Ok(vec![]);
        }

        let content = std::fs::read_to_string(mcp_path)?;
        // Claude MCP config format: {"mcpServers": {"name": {"command": "...", "args": [...]}}}
        let raw: serde_json::Value = serde_json::from_str(&content)?;

        let mut configs = Vec::new();
        if let Some(servers) = raw.get("mcpServers").and_then(|s| s.as_object()) {
            for (name, cfg) in servers {
                let command = cfg.get("command")
                    .and_then(|c| c.as_str())
                    .unwrap_or("")
                    .to_string();
                let args = cfg.get("args")
                    .and_then(|a| a.as_array())
                    .map(|arr| arr.iter().filter_map(|v| v.as_str()).map(String::from).collect())
                    .unwrap_or_default();

                // Support SSE transport: {"url": "http://..."}
                let url = cfg.get("url")
                    .and_then(|u| u.as_str())
                    .map(|s| s.to_string());

                configs.push(McpServerConfig {
                    name: name.clone(),
                    command,
                    args,
                    url,
                    auto_connect: true,
                });
            }
        }

        Ok(configs)
    }

    /// Register an SSE-based MCP server by URL (e.g. running in Docker)
    pub fn add_sse_server(&mut self, name: impl Into<String>, url: impl Into<String>) {
        let cfg = McpServerConfig {
            name: name.into(),
            command: String::new(),
            args: vec![],
            url: Some(url.into()),
            auto_connect: true,
        };
        self.add_config(cfg);
    }

    pub fn add_config(&mut self, config: McpServerConfig) {
        let state = McpServerState {
            config: config.clone(),
            connected: false,
            tools: vec![],
            error: None,
        };
        self.states.insert(config.name.clone(), state);
        self.configs.push(config);
    }

    pub async fn connect(&mut self, name: &str) -> Result<()> {
        let config = self.configs.iter().find(|c| c.name == name)
            .ok_or_else(|| anyhow::anyhow!("Unknown MCP server: {}", name))?
            .clone();

        // Choose transport: SSE if url is set, otherwise stdio
        let client = if let Some(ref url) = config.url {
            McpClient::connect_sse(&config.name, url).await?
        } else {
            let args: Vec<&str> = config.args.iter().map(|s| s.as_str()).collect();
            let (c, _child) = McpClient::connect_stdio(&config.name, &config.command, &args).await?;
            c
        };

        let tools = client.tools().to_vec();

        if let Some(state) = self.states.get_mut(name) {
            state.connected = true;
            state.tools = tools;
            state.error = None;
        }

        self.connected.insert(name.to_string(), client);
        Ok(())
    }

    pub fn disconnect(&mut self, name: &str) {
        self.connected.remove(name);
        if let Some(state) = self.states.get_mut(name) {
            state.connected = false;
        }
    }

    pub fn get_client(&self, name: &str) -> Option<&McpClient> {
        self.connected.get(name)
    }

    pub fn states(&self) -> impl Iterator<Item = &McpServerState> {
        self.states.values()
    }

    pub fn all_tools(&self) -> Vec<(&str, &McpTool)> {
        self.states.iter()
            .flat_map(|(name, state)| {
                state.tools.iter().map(move |t| (name.as_str(), t))
            })
            .collect()
    }

    pub fn config_for(&self, name: &str) -> Option<&McpServerConfig> {
        self.configs.iter().find(|c| c.name == name)
    }

    pub fn mark_connected(&mut self, name: &str, tools: Vec<McpTool>) {
        if let Some(state) = self.states.get_mut(name) {
            state.connected = true;
            state.tools = tools;
            state.error = None;
        }
    }

    pub fn mark_failed(&mut self, name: &str, error: &str) {
        if let Some(state) = self.states.get_mut(name) {
            state.connected = false;
            state.error = Some(error.to_string());
        }
    }

    pub fn connected_count(&self) -> usize {
        self.states.values().filter(|s| s.connected).count()
    }
}
