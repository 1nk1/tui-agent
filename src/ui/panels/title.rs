use ratatui::{Frame, layout::Rect, style::{Modifier, Style}, text::{Line, Span}, widgets::Paragraph};

use crate::app::App;
use crate::ui::Theme;

pub fn render(f: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let running = app.agent_pool.running_count();
    let pending = app.task_queue.pending_count();
    let cost = app.agent_pool.total_cost_usd();
    let mcp_count = app.mcp_registry.connected_count();
    let skills_count = app.skill_registry.count();

    let line = Line::from(vec![
        Span::styled(" ◈ Agent Orchestrator", Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)),
        Span::styled("  │  ", Style::default().fg(theme.border)),
        Span::styled(format!("agents: {}/{}", running, app.agent_pool.all().count()),
            Style::default().fg(if running > 0 { theme.running } else { theme.text_dim })),
        Span::styled("  pending: ", Style::default().fg(theme.text_dim)),
        Span::styled(format!("{}", pending), Style::default().fg(theme.warning)),
        Span::styled("  mcp: ", Style::default().fg(theme.text_dim)),
        Span::styled(format!("{}", mcp_count), Style::default().fg(theme.success)),
        Span::styled("  skills: ", Style::default().fg(theme.text_dim)),
        Span::styled(format!("{}", skills_count), Style::default().fg(theme.text_dim)),
        Span::styled(format!("  ${:.4}", cost), Style::default().fg(theme.text_dim)),
    ]);

    f.render_widget(Paragraph::new(line), area);
}
