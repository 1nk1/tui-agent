use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState},
};

use crate::agent::AgentStatus;
use crate::app::App;
use crate::ui::{state::FocusPanel, Theme};

pub fn render(f: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let focused = app.ui.focus == FocusPanel::Agents;

    let block = Block::default()
        .title(Span::styled(" Agents ", theme.title_style()))
        .borders(Borders::ALL)
        .border_style(theme.border_style(focused));

    let agents = app.agent_pool.sorted_by_kind();

    let items: Vec<ListItem> = agents.iter().map(|agent| {
        let status_label = agent.status.label();
        let (indicator, color) = theme.agent_status_indicator(status_label);
        let name = agent.name();

        let extra = match &agent.status {
            AgentStatus::Running { task_id, started_at } => {
                let elapsed = (chrono::Utc::now() - *started_at).num_seconds();
                let title = app.active_tasks.get(task_id)
                    .map(|t| t.title.chars().take(10).collect::<String>())
                    .unwrap_or_default();
                format!(" {}s {}", elapsed, title)
            }
            AgentStatus::Error(e) => {
                format!(" err:{}", e.chars().take(8).collect::<String>())
            }
            _ => String::new(),
        };

        let tokens = agent.token_usage.output_tokens;
        let token_str = if tokens > 1000 {
            format!(" {}k", tokens / 1000)
        } else if tokens > 0 {
            format!(" {}t", tokens)
        } else {
            String::new()
        };

        let done = agent.tasks_completed;
        let done_str = if done > 0 {
            format!(" ✓{}", done)
        } else {
            String::new()
        };

        Line::from(vec![
            Span::styled(format!(" {} ", indicator), Style::default().fg(color)),
            Span::styled(
                format!("{:<13}", name.chars().take(13).collect::<String>()),
                Style::default().fg(theme.text),
            ),
            Span::styled(
                format!("{}{}{}", extra, token_str, done_str),
                Style::default().fg(color).add_modifier(Modifier::DIM),
            ),
        ])
    }).map(ListItem::new).collect();

    let mut state = ListState::default();
    state.select(Some(app.ui.selected_agent.min(items.len().saturating_sub(1))));

    let list = List::new(items)
        .block(block)
        .highlight_style(
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶ ");

    f.render_stateful_widget(list, area, &mut state);
}
