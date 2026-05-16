mod agent;
mod app;
mod claude;
mod claude_flow;
mod config;
mod forge;
mod mcp;
mod obsidian;
mod skills;
mod task;
mod ui;
mod web;
#[cfg(feature = "voice")]
mod voice;

use anyhow::Result;
use tracing_subscriber::{EnvFilter, fmt};
use tracing_appender::rolling;

#[tokio::main]
async fn main() -> Result<()> {
    let log_dir = dirs::cache_dir()
        .unwrap_or_default()
        .join("agent-orchestrator");
    std::fs::create_dir_all(&log_dir)?;

    let file_appender = rolling::daily(&log_dir, "ao.log");
    let (non_blocking, _guard) = tracing_appender::non_blocking(file_appender);
    fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("info".parse()?))
        .with_writer(non_blocking)
        .with_ansi(false)
        .init();

    tracing::info!("Agent Orchestrator starting");

    let mut app = app::App::new().await?;
    app.run().await?;

    Ok(())
}
