use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use uuid::Uuid;
use libc;

use crate::agent::{AgentKind, AgentPool, AgentRegistry};
use crate::claude::{ClaudeRunner, RunnerEvent, RunnerPayload, SessionManager};
use crate::claude::parser::OutputChunk;
use crate::claude_flow::{ClaudeFlowRunner, runner::HealthResponse};
use crate::forge::ForgeRunner;
use crate::config::Config;
use crate::mcp::{McpClient, McpRegistry};
use crate::mcp::protocol::McpTool;
use crate::obsidian::ObsidianVault;
use crate::skills::SkillRegistry;
use crate::task::{Priority, Task, TaskId, TaskQueue, TaskStatus, TaskStore};
use crate::ui::state::{FocusPanel, AGENT_KINDS};
use crate::ui::UiState;
use crate::web::{WebShared, WebTaskRequest};
use crate::web::state::{StateSnapshot, WsEvent};

pub enum AppEvent {
    Runner(RunnerEvent),
    Key(KeyEvent),
    NewTask { title: String, description: String, agent: AgentKind, priority: Priority },
    CancelTask(Uuid),
    ConnectMcp(String),
    McpConnected { name: String, tools: Vec<McpTool> },
    McpFailed { name: String, error: String },
    VoiceTranscription(String),
    WebTask(WebTaskRequest),
    ClaudeFlowHealth(Result<HealthResponse, String>),
    Tick,
    Quit,
}

// WebTaskRequest is not Debug, handle it via a wrapper
impl std::fmt::Debug for AppEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Runner(e) => write!(f, "Runner({:?})", e),
            Self::Key(k) => write!(f, "Key({:?})", k),
            Self::NewTask { title, agent, .. } => write!(f, "NewTask({} {:?})", title, agent),
            Self::CancelTask(id) => write!(f, "CancelTask({})", id),
            Self::ConnectMcp(n) => write!(f, "ConnectMcp({})", n),
            Self::McpConnected { name, tools } => write!(f, "McpConnected({}, {} tools)", name, tools.len()),
            Self::McpFailed { name, error } => write!(f, "McpFailed({}: {})", name, error),
            Self::VoiceTranscription(t) => write!(f, "VoiceTranscription({})", t),
            Self::WebTask(_) => write!(f, "WebTask(..)"),
            Self::ClaudeFlowHealth(r) => write!(f, "ClaudeFlowHealth({:?})", r.is_ok()),
            Self::Tick => write!(f, "Tick"),
            Self::Quit => write!(f, "Quit"),
        }
    }
}

pub struct App {
    pub config: Config,
    pub agent_pool: AgentPool,
    pub agent_registry: AgentRegistry,
    pub task_queue: TaskQueue,
    pub active_tasks: HashMap<TaskId, Task>,
    pub done_tasks: Vec<Task>,
    pub task_store: TaskStore,
    pub session_mgr: SessionManager,
    pub mcp_registry: McpRegistry,
    pub skill_registry: SkillRegistry,
    pub vault: Option<ObsidianVault>,
    pub ui: UiState,
    pub log_buffer: VecDeque<String>,
    pub web: Arc<WebShared>,
    pub task_pids: HashMap<TaskId, u32>,
    pub claude_flow_health: Option<HealthResponse>,
    pub claude_flow_grpc_alive: bool,

    event_tx: mpsc::Sender<AppEvent>,
    event_rx: mpsc::Receiver<AppEvent>,
    runner_tx: mpsc::Sender<RunnerEvent>,
}

impl App {
    pub async fn new() -> Result<Self> {
        let config = Config::load()?;

        std::fs::create_dir_all(&config.orchestrator.workspace_dir)?;

        let agent_registry = AgentRegistry::load(&config.orchestrator.agents_config)?;
        let mut agent_pool = AgentPool::new(config.claude.max_parallel);

        for def in agent_registry.all() {
            agent_pool.spawn(def.clone());
        }

        let task_store = TaskStore::open(&config.orchestrator.db_path)?;
        let skill_registry = SkillRegistry::load(&config.orchestrator.skills_dir)?;

        let mut mcp_registry = McpRegistry::new();
        if let Ok(cfgs) = McpRegistry::load_from_claude_config(&config.orchestrator.mcp_config) {
            for cfg in cfgs {
                mcp_registry.add_config(cfg);
            }
        }
        // Auto-probe local SSE servers only if no existing config points to the same URL
        for (name, url) in &[
            ("sequential-thinking", "http://localhost:8001/sse"),
        ] {
            let url_taken = mcp_registry.states()
                .any(|s| s.config.url.as_deref() == Some(url));
            let name_taken = mcp_registry.states()
                .any(|s| s.config.name == *name);
            if !url_taken && !name_taken {
                mcp_registry.add_sse_server(*name, *url);
            }
        }

        let vault = config.obsidian.as_ref().map(|o| ObsidianVault::open(o.vault_path.clone()));

        let (event_tx, event_rx) = mpsc::channel(512);
        let (runner_tx, mut runner_rx) = mpsc::channel::<RunnerEvent>(256);

        let bridge_tx = event_tx.clone();
        tokio::spawn(async move {
            while let Some(ev) = runner_rx.recv().await {
                let _ = bridge_tx.send(AppEvent::Runner(ev)).await;
            }
        });

        // Web server setup
        let web = WebShared::new();
        let (web_task_tx, mut web_task_rx) = mpsc::channel::<WebTaskRequest>(64);

        // Bridge web task requests into main event loop
        let web_bridge_tx = event_tx.clone();
        tokio::spawn(async move {
            while let Some(req) = web_task_rx.recv().await {
                let _ = web_bridge_tx.send(AppEvent::WebTask(req)).await;
            }
        });

        // Start HTTP server
        let web_port: u16 = std::env::var("AO_PORT")
            .ok().and_then(|p| p.parse().ok()).unwrap_or(7700);
        let web_shared = web.clone();
        let web_task_tx2 = web_task_tx.clone();
        // AO_STATIC_DIR overrides the default ./web-ui/dist (useful in Docker)
        let static_dir = std::env::var("AO_STATIC_DIR")
            .ok()
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::current_dir().ok().map(|d| d.join("web-ui").join("dist")));
        tokio::spawn(async move {
            if let Err(e) = crate::web::run_server(web_port, web_shared, web_task_tx2, Some(static_dir.unwrap_or_default())).await {
                tracing::error!("Web server error: {}", e);
            }
        });

        let skills_count = skill_registry.count();
        let mut app = Self {
            config,
            agent_pool,
            agent_registry,
            task_queue: TaskQueue::new(),
            active_tasks: HashMap::new(),
            done_tasks: Vec::new(),
            task_store,
            session_mgr: SessionManager::new(),
            mcp_registry,
            skill_registry,
            vault,
            ui: UiState::new(),
            log_buffer: VecDeque::with_capacity(2000),
            web,
            task_pids: HashMap::new(),
            claude_flow_health: None,
            claude_flow_grpc_alive: false,
            event_tx,
            event_rx,
            runner_tx,
        };

        app.log(format!("Agent Orchestrator v{} ready. Skills: {}. Web: http://127.0.0.1:{}",
            env!("CARGO_PKG_VERSION"), skills_count, web_port));
        Ok(app)
    }

    pub fn log(&mut self, msg: impl Into<String>) {
        let ts = chrono::Local::now().format("%H:%M:%S");
        let line = format!("[{}] {}", ts, msg.into());
        tracing::info!("{}", &line);
        if self.log_buffer.len() >= 2000 {
            self.log_buffer.pop_front();
        }
        self.log_buffer.push_back(line);
    }

    pub async fn run(&mut self) -> Result<()> {
        crossterm::terminal::enable_raw_mode()?;
        let mut stdout = std::io::stdout();
        crossterm::execute!(
            stdout,
            crossterm::terminal::EnterAlternateScreen,
            crossterm::event::EnableMouseCapture,
        )?;

        let backend = ratatui::backend::CrosstermBackend::new(stdout);
        let mut terminal = ratatui::Terminal::new(backend)?;

        // Verify claude binary and emit a prominent startup line
        {
            let binary = self.config.claude.binary.clone();
            match tokio::process::Command::new(&binary)
                .arg("--version")
                .output()
                .await
            {
                Ok(out) if out.status.success() => {
                    let ver = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    self.log(format!("✓ {}  |  {} agents  |  type task → Enter", ver, self.agent_pool.all().count()));
                }
                _ => {
                    self.log(format!("⚠  claude binary '{}' not found — tasks will fail!", binary));
                }
            }
        }

        // Schedule MCP auto-connect as background events (don't block TUI startup)
        let mcp_names: Vec<String> = self.mcp_registry.states()
            .filter(|s| s.config.auto_connect && !s.connected)
            .map(|s| s.config.name.clone())
            .collect();
        if !mcp_names.is_empty() {
            let mcp_tx = self.event_tx.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(500)).await;
                for name in mcp_names {
                    let _ = mcp_tx.send(AppEvent::ConnectMcp(name)).await;
                }
            });
        }

        // ClaudeFlow health probe (HTTP + gRPC port check)
        {
            let cf_tx = self.event_tx.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(800)).await;
                let result = ClaudeFlowRunner::health("http://localhost:8811").await
                    .map_err(|e| e.to_string());
                let _ = cf_tx.send(AppEvent::ClaudeFlowHealth(result)).await;
            });
        }

        // Tick
        let tick_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(200));
            loop {
                interval.tick().await;
                if tick_tx.send(AppEvent::Tick).await.is_err() {
                    break;
                }
            }
        });

        // Keyboard input
        let input_tx = self.event_tx.clone();
        tokio::spawn(async move {
            loop {
                match event::poll(Duration::from_millis(20)) {
                    Ok(true) => {
                        if let Ok(Event::Key(key)) = event::read() {
                            // Only process Press events (ignore Repeat/Release on some terminals)
                            if key.kind == KeyEventKind::Press {
                                let is_quit = key.code == KeyCode::Char('q')
                                    && key.modifiers.contains(KeyModifiers::CONTROL);
                                let _ = input_tx.send(AppEvent::Key(key)).await;
                                if is_quit {
                                    break;
                                }
                            }
                        }
                    }
                    Ok(false) => {}
                    Err(_) => break,
                }
            }
        });

        let result = self.event_loop(&mut terminal).await;

        crossterm::terminal::disable_raw_mode()?;
        crossterm::execute!(
            std::io::stdout(),
            crossterm::terminal::LeaveAlternateScreen,
            crossterm::event::DisableMouseCapture,
        )?;
        terminal.show_cursor()?;

        result
    }

    async fn event_loop(
        &mut self,
        terminal: &mut ratatui::Terminal<ratatui::backend::CrosstermBackend<std::io::Stdout>>,
    ) -> Result<()> {
        loop {
            terminal.draw(|f| crate::ui::render(f, self))?;

            match self.event_rx.recv().await {
                Some(AppEvent::Quit) => break,

                Some(AppEvent::Key(key)) => {
                    if self.handle_key(key).await {
                        break;
                    }
                }

                Some(AppEvent::Tick) => {
                    self.ui.tick_count = self.ui.tick_count.wrapping_add(1);
                    self.schedule_pending_tasks().await;
                    // Periodic snapshot every ~5 ticks (~1s) to keep web clients updated
                    static TICK_COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                    let n = TICK_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if n % 5 == 0 {
                        self.push_web_snapshot().await;
                    }
                }

                Some(AppEvent::Runner(ev)) => {
                    self.handle_runner_event(ev).await;
                }

                Some(AppEvent::NewTask { title, description, agent, priority }) => {
                    let task = Task::new(&title, description, agent).with_priority(priority);
                    self.log(format!("Queued: [{}] {}", task.agent_kind, task.title));
                    self.task_store.insert_task(&task).ok();
                    self.task_queue.push(task);
                    self.push_web_snapshot().await;
                }

                Some(AppEvent::CancelTask(id)) => {
                    if self.task_queue.cancel(id) {
                        self.log(format!("Task {} cancelled", id));
                    }
                }

                Some(AppEvent::ConnectMcp(name)) => {
                    if let Some(cfg) = self.mcp_registry.config_for(&name).cloned() {
                        self.log(format!("MCP connecting: {}…", name));
                        let tx = self.event_tx.clone();
                        tokio::spawn(async move {
                            let result = if let Some(ref url) = cfg.url {
                                tokio::time::timeout(
                                    Duration::from_secs(10),
                                    McpClient::connect_sse(&name, url),
                                ).await
                                .map_err(|_| anyhow::anyhow!("timeout (10s)"))
                                .and_then(|r| r)
                                .map(|client| client.tools().to_vec())
                            } else {
                                let args: Vec<String> = cfg.args.clone();
                                let args_ref: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
                                tokio::time::timeout(
                                    Duration::from_secs(10),
                                    McpClient::connect_stdio(&name, &cfg.command, &args_ref),
                                ).await
                                .map_err(|_| anyhow::anyhow!("timeout (10s)"))
                                .and_then(|r| r.map(|(c, _)| c.tools().to_vec()))
                            };

                            match result {
                                Ok(tools) => {
                                    let _ = tx.send(AppEvent::McpConnected { name, tools }).await;
                                }
                                Err(e) => {
                                    let _ = tx.send(AppEvent::McpFailed { name, error: e.to_string() }).await;
                                }
                            }
                        });
                    } else {
                        self.log(format!("Unknown MCP server: {}", name));
                    }
                }

                Some(AppEvent::McpConnected { name, tools }) => {
                    let count = tools.len();
                    self.mcp_registry.mark_connected(&name, tools);
                    self.log(format!("MCP connected: {} ({} tools)", name, count));
                    self.push_web_snapshot().await;
                }

                Some(AppEvent::McpFailed { name, error }) => {
                    self.mcp_registry.mark_failed(&name, &error);
                    self.log(format!("MCP failed {}: {}", name, error));
                    self.push_web_snapshot().await;
                }

                Some(AppEvent::VoiceTranscription(text)) => {
                    self.ui.command_input = text;
                    self.log("Voice input received");
                }

                Some(AppEvent::ClaudeFlowHealth(result)) => {
                    match result {
                        Ok(h) => {
                            // Also probe gRPC port
                            let grpc_alive = tokio::net::TcpStream::connect("127.0.0.1:50051")
                                .await.is_ok();
                            self.log(format!(
                                "ClaudeFlow HTTP v{} ✓ container:{} workers:{} | gRPC:50051 {}",
                                h.version, h.container,
                                h.active_workers,
                                if grpc_alive { "✓" } else { "✗" },
                            ));
                            self.claude_flow_grpc_alive = grpc_alive;
                            self.claude_flow_health = Some(h);
                        }
                        Err(e) => {
                            self.log(format!("ClaudeFlow HTTP ✗ {}", e));
                            self.claude_flow_health = None;
                        }
                    }
                }

                Some(AppEvent::WebTask(req)) => {
                    let task = Task::new(&req.title, req.description, req.agent)
                        .with_priority(req.priority);
                    let task_id = task.id;
                    self.log(format!("Web task queued: [{}] {}", task.agent_kind, task.title));
                    self.task_store.insert_task(&task).ok();
                    self.task_queue.push(task);
                    let _ = req.reply.send(task_id);
                    self.push_web_snapshot().await;
                }

                None => break,
            }
        }
        Ok(())
    }

    /// Push current state snapshot to all WebSocket clients
    async fn push_web_snapshot(&self) {
        let snapshot = StateSnapshot::from_app(self);
        self.web.update(snapshot).await;
    }

    /// Emit a targeted WS event without full snapshot
    fn emit_web_log(&self, line: &str) {
        self.web.emit(WsEvent::LogLine { line: line.to_string() });
    }

    /// Returns true to signal quit
    async fn handle_key(&mut self, key: KeyEvent) -> bool {
        // Global shortcuts
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('q') => return true,
                KeyCode::Char('v') => {
                    self.ui.toggle_voice();
                    return false;
                }
                KeyCode::Char('l') => {
                    self.ui.command_input.clear();
                    return false;
                }
                KeyCode::Char(',') => {
                    self.ui.modal_open = !self.ui.modal_open;
                    self.ui.modal_selected = 0;
                    return false;
                }
                KeyCode::Char('x') => {
                    // Stop running task (SIGTERM) OR cancel pending task
                    let task_id = self.ui.active_task_tab
                        .or_else(|| self.active_tasks.keys().next().copied());
                    if let Some(tid) = task_id {
                        if let Some(&pid) = self.task_pids.get(&tid) {
                            unsafe { libc::kill(pid as i32, libc::SIGTERM); }
                            self.log(format!("\u{21af} Sent SIGTERM to task {}", &tid.to_string()[..8]));
                        }
                    } else {
                        // No running task — cancel first pending task
                        let pending_id = self.task_queue.pending_tasks()
                            .first()
                            .map(|t| t.id);
                        if let Some(pid) = pending_id {
                            if self.task_queue.cancel(pid) {
                                self.log(format!("\u{21af} Cancelled pending task {}", &pid.to_string()[..8]));
                            }
                        }
                    }
                    return false;
                }
                KeyCode::Tab => {
                    // Ctrl+Tab: always cycle panels
                    self.ui.focus = match self.ui.focus {
                        FocusPanel::Command => FocusPanel::Agents,
                        FocusPanel::Agents => FocusPanel::Tasks,
                        FocusPanel::Tasks => FocusPanel::Output,
                        FocusPanel::Output => FocusPanel::Command,
                    };
                    return false;
                }
                _ => {}
            }
        }

        match key.code {
            KeyCode::Tab if key.modifiers.contains(KeyModifiers::SHIFT) => {
                // Shift+Tab: cycle agent backward
                if self.ui.focus == FocusPanel::Command {
                    let len = AGENT_KINDS.len();
                    self.ui.command_agent = (self.ui.command_agent + len - 1) % len;
                }
            }

            KeyCode::Tab => {
                if self.ui.modal_open {
                    if self.ui.modal_input_active {
                        // Tab in input = confirm & submit
                    } else {
                        self.ui.modal_tab = (self.ui.modal_tab + 1) % 3;
                        self.ui.modal_selected = 0;
                    }
                } else if self.ui.focus == FocusPanel::Command {
                    // Cycle command_agent forward
                    self.ui.command_agent = (self.ui.command_agent + 1) % AGENT_KINDS.len();
                } else {
                    self.ui.focus = match self.ui.focus {
                        FocusPanel::Command => FocusPanel::Agents,
                        FocusPanel::Agents => FocusPanel::Tasks,
                        FocusPanel::Tasks => FocusPanel::Output,
                        FocusPanel::Output => FocusPanel::Command,
                    };
                }
            }

            KeyCode::Enter => {
                if self.ui.modal_open && self.ui.modal_tab == 1 {
                    // Agents tab: close modal, jump to that agent's output
                    let agents: Vec<_> = self.agent_pool.sorted_by_kind();
                    if let Some(agent) = agents.get(self.ui.modal_selected) {
                        if let crate::agent::AgentStatus::Running { task_id, .. } = agent.status {
                            self.ui.active_task_tab = Some(task_id);
                        }
                    }
                    self.ui.modal_open = false;
                } else if self.ui.modal_open && self.ui.modal_tab == 0 {
                    if self.ui.modal_input_active {
                        // Confirm: add new MCP SSE server from input
                        let raw = self.ui.modal_input.trim().to_string();
                        self.ui.modal_input.clear();
                        self.ui.modal_input_active = false;
                        if !raw.is_empty() {
                            // Format: "name url" or just url
                            let (name, url) = if let Some((n, u)) = raw.split_once(' ') {
                                (n.trim().to_string(), u.trim().to_string())
                            } else {
                                // derive name from URL host
                                let name = raw.split("//").nth(1)
                                    .and_then(|s| s.split('/').next())
                                    .and_then(|s| s.split(':').next())
                                    .unwrap_or("mcp")
                                    .to_string();
                                (name, raw)
                            };
                            self.mcp_registry.add_sse_server(&name, &url);
                            self.log(format!("MCP added: {} → {}", name, url));
                            let tx = self.event_tx.clone();
                            tokio::spawn(async move {
                                let _ = tx.send(AppEvent::ConnectMcp(name)).await;
                            });
                        }
                    } else {
                        // Toggle connection of selected MCP server
                        let server_names: Vec<String> = self.mcp_registry.states()
                            .map(|s| s.config.name.clone())
                            .collect();
                        if let Some(name) = server_names.get(self.ui.modal_selected) {
                            let name = name.clone();
                            let is_connected = self.mcp_registry.states()
                                .find(|s| s.config.name == name)
                                .map(|s| s.connected)
                                .unwrap_or(false);
                            if is_connected {
                                self.mcp_registry.disconnect(&name);
                                self.log(format!("MCP disconnected: {}", name));
                            } else {
                                let tx = self.event_tx.clone();
                                tokio::spawn(async move {
                                    let _ = tx.send(AppEvent::ConnectMcp(name)).await;
                                });
                            }
                        }
                    }
                } else if !self.ui.modal_open && self.ui.focus == FocusPanel::Command {
                    let input: String = self.ui.command_input.drain(..).collect();
                    self.submit_command(input);
                }
            }

            KeyCode::Backspace => {
                if self.ui.modal_open && self.ui.modal_input_active {
                    self.ui.modal_input.pop();
                } else if self.ui.focus == FocusPanel::Command {
                    self.ui.command_input.pop();
                }
            }

            KeyCode::Esc => {
                if self.ui.modal_open && self.ui.modal_input_active {
                    self.ui.modal_input.clear();
                    self.ui.modal_input_active = false;
                } else if self.ui.modal_open {
                    self.ui.modal_open = false;
                } else {
                    self.ui.command_input.clear();
                    self.ui.focus = FocusPanel::Command;
                }
            }

            KeyCode::Up => {
                if self.ui.modal_open {
                    self.ui.modal_selected = self.ui.modal_selected.saturating_sub(1);
                } else {
                    match self.ui.focus {
                        FocusPanel::Agents => {
                            self.ui.selected_agent = self.ui.selected_agent.saturating_sub(1);
                        }
                        FocusPanel::Tasks => {
                            // Navigate DONE column (shown in reverse order)
                            let done_len = self.done_tasks.len();
                            if done_len > 0 {
                                let current_idx = self.ui.selected_done_id
                                    .and_then(|id| self.done_tasks.iter().rposition(|t| t.id == id))
                                    .unwrap_or(done_len - 1);
                                let new_idx = if current_idx + 1 < done_len {
                                    current_idx + 1
                                } else {
                                    current_idx
                                };
                                self.ui.selected_done_id = Some(self.done_tasks[new_idx].id);
                            }
                        }
                        FocusPanel::Output => {
                            // Up = scroll toward older content (increase distance from bottom)
                            self.ui.output_scroll += 3;
                        }
                        _ => {}
                    }
                }
            }

            KeyCode::Down => {
                if self.ui.modal_open {
                    self.ui.modal_selected += 1;
                } else {
                    match self.ui.focus {
                        FocusPanel::Agents => {
                            let max = self.agent_pool.all().count().saturating_sub(1);
                            self.ui.selected_agent = (self.ui.selected_agent + 1).min(max);
                        }
                        FocusPanel::Tasks => {
                            // Navigate DONE column (shown in reverse order — newest on top)
                            let done_len = self.done_tasks.len();
                            if done_len > 0 {
                                let current_idx = self.ui.selected_done_id
                                    .and_then(|id| self.done_tasks.iter().rposition(|t| t.id == id))
                                    .unwrap_or(done_len - 1);
                                let new_idx = current_idx.saturating_sub(1);
                                self.ui.selected_done_id = Some(self.done_tasks[new_idx].id);
                            }
                        }
                        FocusPanel::Output => {
                            // Down = scroll toward newest content (decrease distance from bottom)
                            self.ui.output_scroll = self.ui.output_scroll.saturating_sub(3);
                        }
                        _ => {}
                    }
                }
            }

            KeyCode::PageUp => {
                if self.ui.focus == FocusPanel::Output || !self.ui.modal_open {
                    self.ui.output_scroll += 20;
                }
            }

            KeyCode::PageDown => {
                if self.ui.focus == FocusPanel::Output || !self.ui.modal_open {
                    self.ui.output_scroll = self.ui.output_scroll.saturating_sub(20);
                }
            }

            KeyCode::Char('?') if !self.ui.modal_open => {
                self.ui.modal_open = true;
                self.ui.modal_tab = 0;
                self.ui.modal_selected = 0;
            }

            KeyCode::Char('n') if self.ui.modal_open && self.ui.modal_tab == 0 && !self.ui.modal_input_active => {
                // 'n' in MCP tab → open "add server" input
                self.ui.modal_input.clear();
                self.ui.modal_input_active = true;
            }

            KeyCode::Char(c) => {
                if self.ui.modal_open && self.ui.modal_input_active {
                    self.ui.modal_input.push(c);
                } else if !self.ui.modal_open {
                    if self.ui.focus == FocusPanel::Command || self.ui.focus == FocusPanel::Output {
                        self.ui.focus = FocusPanel::Command;
                        self.ui.command_input.push(c);
                    }
                }
            }

            _ => {}
        }
        false
    }

    async fn schedule_pending_tasks(&mut self) {
        while self.agent_pool.has_capacity() {
            let available: Vec<AgentKind> = self.agent_pool.all()
                .filter(|a| a.status.is_available())
                .map(|a| a.kind().clone())
                .collect();

            if available.is_empty() { break; }

            match self.task_queue.pop_any_available(&available) {
                Some((task, kind)) => {
                    if let Some(agent_id) = self.agent_pool.available_of_kind(&kind) {
                        self.launch_task(task, agent_id).await;
                    } else {
                        self.task_queue.push(task);
                        break;
                    }
                }
                None => break,
            }
        }
    }

    async fn launch_task(&mut self, mut task: Task, agent_id: Uuid) {
        let def = self.agent_pool.get(agent_id)
            .map(|a| a.definition.clone())
            .expect("agent exists");

        self.log(format!("▶ '{}' → {}", task.title, def.kind));
        self.agent_pool.mark_running(agent_id, task.id);
        self.session_mgr.start(task.id, agent_id);
        self.task_store.update_status(task.id, "running", None).ok();
        self.ui.active_task_tab = Some(task.id);
        self.ui.output_scroll = 0; // reset to auto-follow when new task starts

        let task_id = task.id;
        task.status = TaskStatus::Running { agent_id, started_at: chrono::Utc::now() };
        self.active_tasks.insert(task_id, task.clone());

        let tx = self.runner_tx.clone();
        let timeout = self.config.claude.timeout_secs;

        if task.agent_kind.is_claude_flow_agent() {
            let cf_type = task.agent_kind.claude_flow_agent_type().to_string();
            let runner = ClaudeFlowRunner::new("http://localhost:8811", timeout);
            tokio::spawn(async move {
                if let Err(e) = runner.run(&task, agent_id, &cf_type, tx.clone()).await {
                    let _ = tx.send(RunnerEvent {
                        task_id,
                        agent_id,
                        payload: RunnerPayload::Error(e.to_string()),
                    }).await;
                }
            });
        } else if task.agent_kind.is_forge_agent() {
            let forge_agent_id = task.agent_kind.forge_agent_id().to_string();
            let runner = ForgeRunner::new("forge", timeout);
            tokio::spawn(async move {
                if let Err(e) = runner.run(&task, agent_id, &forge_agent_id, tx.clone()).await {
                    let _ = tx.send(RunnerEvent {
                        task_id,
                        agent_id,
                        payload: RunnerPayload::Error(e.to_string()),
                    }).await;
                }
            });
        } else {
            let runner = ClaudeRunner::new(
                &self.config.claude.binary,
                &self.config.claude.default_model,
                timeout,
            );
            tokio::spawn(async move {
                if let Err(e) = runner.run(&task, &def, agent_id, tx.clone()).await {
                    let _ = tx.send(RunnerEvent {
                        task_id,
                        agent_id,
                        payload: RunnerPayload::Error(e.to_string()),
                    }).await;
                }
            });
        }
    }

    async fn handle_runner_event(&mut self, ev: RunnerEvent) {
        match &ev.payload {
            RunnerPayload::Started { pid } => {
                self.log(format!("pid={} task={}", pid, &ev.task_id.to_string()[..8]));
                self.task_pids.insert(ev.task_id, *pid);
            }

            RunnerPayload::Chunk(chunk) => {
                let task_id = ev.task_id;
                if let Some(session) = self.session_mgr.get_mut(task_id) {
                    match chunk {
                        OutputChunk::Text(t) => {
                            session.push_text(t);
                            self.task_store.append_output(task_id, t).ok();
                            // Emit individual chunk to web (avoid full snapshot for perf)
                            self.web.emit(WsEvent::OutputChunk {
                                task_id,
                                text: t.clone(),
                            });
                        }
                        OutputChunk::ToolCall { name, input } => {
                            let summary = format!(
                                "[tool: {}{}]\n",
                                name,
                                input.get("path")
                                    .or(input.get("command"))
                                    .map(|v| format!(" {}", v))
                                    .unwrap_or_default()
                            );
                            session.push_text(&summary);
                            session.push_tool_call(name.clone(), input.clone());
                        }
                        OutputChunk::Usage(u) => {
                            session.add_usage(u);
                            self.agent_pool.add_token_usage(ev.agent_id, u);
                        }
                        _ => {}
                    }
                }
            }

            RunnerPayload::Finished { exit_code } => {
                let success = *exit_code == 0;
                let status = if success { "done" } else { "failed" };
                self.task_store.update_status(ev.task_id, status, None).ok();
                self.agent_pool.mark_completed(ev.agent_id);
                self.task_pids.remove(&ev.task_id);

                // Collect stats before mutating session
                let (cost, tokens_out, total_tools, tool_breakdown, elapsed_secs) = {
                    let s = self.session_mgr.get(ev.task_id);
                    let cost = s.map(|s| s.usage().estimated_cost_usd()).unwrap_or(0.0);
                    let tokens_out = s.map(|s| s.usage().output_tokens).unwrap_or(0);
                    let elapsed = self.active_tasks.get(&ev.task_id)
                        .and_then(|t| if let TaskStatus::Running { started_at, .. } = &t.status {
                            Some((chrono::Utc::now() - *started_at).num_seconds())
                        } else { None })
                        .unwrap_or(0);
                    let (total, breakdown) = if let Some(s) = s {
                        let tools = s.tool_calls();
                        let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
                        for tc in tools { *counts.entry(tc.name.as_str()).or_insert(0) += 1; }
                        let mut pairs: Vec<_> = counts.iter().collect();
                        pairs.sort_by(|a, b| b.1.cmp(a.1));
                        let bd = pairs.iter().take(5)
                            .map(|(n, c)| format!("{} ×{}", n, c))
                            .collect::<Vec<_>>().join("  ");
                        (tools.len(), bd)
                    } else { (0, String::new()) };
                    (cost, tokens_out, total, breakdown, elapsed)
                };

                let task_title = self.active_tasks.get(&ev.task_id)
                    .map(|t| t.title.clone()).unwrap_or_default();

                // Inject a visual completion summary into the session output
                if let Some(session) = self.session_mgr.get_mut(ev.task_id) {
                    let icon = if success { "✓  DONE" } else { "✗  FAILED" };
                    let w = 52usize;
                    let bar: String = "━".repeat(w);
                    let tool_line = if !tool_breakdown.is_empty() {
                        format!("\n  {}", tool_breakdown)
                    } else { String::new() };
                    let summary = format!(
                        "\n\n{bar}\n\
                         {icon}\n\
                         {bar}\n\
                           Task    {title}\n\
                           Time    {elapsed}s   Tokens  {tokens}\n\
                           Cost    ${cost:.4}   Tools   {tools} calls{tl}\n\
                         {bar}\n",
                        bar = bar,
                        icon = icon,
                        title = task_title.chars().take(44).collect::<String>(),
                        elapsed = elapsed_secs,
                        tokens = tokens_out,
                        cost = cost,
                        tools = total_tools,
                        tl = tool_line,
                    );
                    session.push_text(&summary);
                }

                if let Some(session) = self.session_mgr.finish(ev.task_id) {
                    self.task_store.save_final_output(ev.task_id, &session.full_text()).ok();
                }

                if let Some(mut task) = self.active_tasks.remove(&ev.task_id) {
                    let icon = if success { "✓" } else { "✗" };
                    self.log(format!("{} '{}' (${:.4})", icon, task.title, cost));
                    task.status = if success {
                        TaskStatus::Completed { finished_at: chrono::Utc::now() }
                    } else {
                        TaskStatus::Failed {
                            reason: format!("exit code {}", exit_code),
                            finished_at: chrono::Utc::now(),
                        }
                    };
                    self.done_tasks.push(task);
                }

                // Switch output tab to next active task, or clear
                self.ui.active_task_tab = self.session_mgr.active_task_ids().into_iter().next();
                self.push_web_snapshot().await;
            }

            RunnerPayload::Error(e) => {
                self.task_store.update_status(ev.task_id, "failed", Some(e)).ok();
                self.agent_pool.mark_failed(ev.agent_id, e.clone());
                self.task_pids.remove(&ev.task_id);

                // Inject error summary before finishing session so it persists in finished deque
                if let Some(session) = self.session_mgr.get_mut(ev.task_id) {
                    let bar: String = "━".repeat(52);
                    let summary = format!(
                        "\n\n{bar}\n✗  FAILED\n{bar}\n  Error: {error}\n{bar}\n",
                        bar = bar,
                        error = e,
                    );
                    session.push_text(&summary);
                }
                self.session_mgr.finish(ev.task_id);

                if let Some(mut task) = self.active_tasks.remove(&ev.task_id) {
                    self.log(format!("✗ '{}': {}", task.title, e));
                    task.status = TaskStatus::Failed {
                        reason: e.clone(),
                        finished_at: chrono::Utc::now(),
                    };
                    self.done_tasks.push(task);
                }

                self.ui.active_task_tab = self.session_mgr.active_task_ids().into_iter().next();
                self.push_web_snapshot().await;
            }
        }
    }

    pub fn submit_command(&mut self, input: String) {
        let input = input.trim().to_string();
        if input.is_empty() { return; }

        // Help
        if input == "?" || input == "help" {
            self.log("Commands: :agent <task>  |  :mcp <name>  |  :skills  |  Tab: panels  |  Ctrl+Q: quit");
            return;
        }

        // :mcp connect
        if let Some(name) = input.strip_prefix(":mcp ") {
            let name = name.trim().to_string();
            let tx = self.event_tx.clone();
            tokio::spawn(async move {
                let _ = tx.send(AppEvent::ConnectMcp(name)).await;
            });
            return;
        }

        // :skills — list loaded skills
        if input == ":skills" {
            let names = self.skill_registry.names().join(", ");
            self.log(format!("Skills ({}): {}", self.skill_registry.count(), names));
            return;
        }

        // Parse :agent description
        let (agent_name, description) = if input.starts_with(':') {
            let rest = &input[1..];
            match rest.split_once(' ') {
                Some((name, desc)) => (name.trim(), desc.trim()),
                None => (rest.trim(), ""),
            }
        } else {
            (AGENT_KINDS[self.ui.command_agent].0, input.as_str())
        };

        if description.is_empty() {
            self.log(format!("Usage: :{} <task description>", agent_name));
            return;
        }

        let agent_kind = parse_agent_kind(agent_name);
        let title: String = description.chars().take(60).collect();
        let tx = self.event_tx.clone();
        let desc = description.to_string();

        tokio::spawn(async move {
            let _ = tx.send(AppEvent::NewTask {
                title,
                description: desc,
                agent: agent_kind,
                priority: Priority::Normal,
            }).await;
        });
    }

    pub fn event_tx(&self) -> mpsc::Sender<AppEvent> {
        self.event_tx.clone()
    }
}

fn parse_agent_kind(name: &str) -> AgentKind {
    match name.to_lowercase().as_str() {
        "coder" | "coderagent" | "code" => AgentKind::CoderAgent,
        "test" | "testengineer" => AgentKind::TestEngineer,
        "bug" | "bugprophet" => AgentKind::BugProphet,
        "review" | "codereviewer" => AgentKind::CodeReviewer,
        "scout" | "contextscout" => AgentKind::ContextScout,
        "doc" | "docwriter" | "docs" => AgentKind::DocWriter,
        "qa" | "qaarchitect" => AgentKind::QAArchitect,
        "knowledge" | "knowledgekeeper" | "keeper" => AgentKind::KnowledgeKeeper,
        "forge" | "forgeagent" => AgentKind::ForgeAgent,
        "sage" | "sageagent" => AgentKind::SageAgent,
        "muse" | "museagent" => AgentKind::MuseAgent,
        "cf-arch" | "cfarch" | "claudeflowarchitect" => AgentKind::ClaudeFlowArchitect,
        "cf-code" | "cfcode" | "claudeflowcoder" => AgentKind::ClaudeFlowCoder,
        "cf-res" | "cfres" | "claudeflowresearcher" => AgentKind::ClaudeFlowResearcher,
        "bmad-ba" | "mary" | "analyst" => AgentKind::BmadAnalyst,
        "bmad-pm" | "john" | "pm" => AgentKind::BmadPm,
        "bmad-ux" | "sally" | "ux" => AgentKind::BmadUx,
        "bmad-arch" | "winston" => AgentKind::BmadArchitect,
        "bmad-dev" | "amelia" => AgentKind::BmadDev,
        "bmad-doc" | "paige" => AgentKind::BmadWriter,
        other => AgentKind::Custom(other.to_string()),
    }
}
