use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Tabs},
};
use crate::app::App;
use crate::ui::Theme;

const TABS: &[&str] = &[" MCP Servers ", " Agents ", " About "];

pub fn render(f: &mut Frame, app: &App, theme: &Theme) {
    // Centered modal: 72% width, 80% height
    let area = f.area();
    let modal_w = (area.width as f32 * 0.72) as u16;
    let modal_h = (area.height as f32 * 0.80) as u16;
    let x = (area.width.saturating_sub(modal_w)) / 2;
    let y = (area.height.saturating_sub(modal_h)) / 2;
    let modal_area = Rect { x, y, width: modal_w, height: modal_h };

    f.render_widget(Clear, modal_area);

    let block = Block::default()
        .title(Span::styled(
            " \u{2699}  Settings  (Esc: close  Tab: switch tab  \u{2191}\u{2193}: select  Enter: action) ",
            Style::default().fg(theme.accent).add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.accent));

    let inner = block.inner(modal_area);
    f.render_widget(block, modal_area);

    // Split: tab bar (2) + content
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(2), Constraint::Min(0)])
        .split(inner);

    // Tab bar
    let tab_titles: Vec<Line> = TABS.iter().map(|t| Line::from(*t)).collect();
    let tabs = Tabs::new(tab_titles)
        .select(app.ui.modal_tab)
        .highlight_style(Style::default().fg(theme.accent).add_modifier(Modifier::BOLD))
        .divider("\u{2502}");
    f.render_widget(tabs, chunks[0]);

    match app.ui.modal_tab {
        0 => render_mcp(f, chunks[1], app, theme),
        1 => render_agents(f, chunks[1], app, theme),
        _ => render_about(f, chunks[1], app, theme),
    }
}

fn render_mcp(f: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    // MCP servers
    let mut servers: Vec<ListItem> = app.mcp_registry.states().map(|s| {
        let status_color = if s.connected { theme.success } else { theme.error };
        let status = if s.connected {
            format!("\u{25cf} connected  {} tools", s.tools.len())
        } else {
            s.error.as_deref()
                .map(|e| format!("\u{2717} {}", e.chars().take(30).collect::<String>()))
                .unwrap_or_else(|| "\u{25cb} disconnected".to_string())
        };
        let transport = if s.config.url.is_some() { "SSE" } else { "stdio" };
        ListItem::new(Line::from(vec![
            Span::styled(
                format!(" {:20} ", s.config.name.chars().take(20).collect::<String>()),
                Style::default().fg(theme.text).add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!("[{}] ", transport), Style::default().fg(theme.text_dim)),
            Span::styled(status, Style::default().fg(status_color)),
        ]))
    }).collect();

    // ClaudeFlow HTTP row
    let cf_color = if app.claude_flow_health.as_ref().map(|h| h.healthy).unwrap_or(false) {
        theme.success
    } else {
        theme.error
    };
    let cf_status = match &app.claude_flow_health {
        Some(h) => format!(
            "\u{25cf} v{}  container:{}  workers:{}/{}  up:{}s",
            h.version, h.container, h.active_workers, 3,
            h.uptime_ms / 1000,
        ),
        None => "\u{25cb} unreachable (localhost:8811)".into(),
    };
    servers.push(ListItem::new(Line::from(vec![
        Span::styled(
            format!(" {:20} ", "ClaudeFlow HTTP"),
            Style::default().fg(theme.accent).add_modifier(Modifier::BOLD),
        ),
        Span::styled("[REST] ", Style::default().fg(theme.text_dim)),
        Span::styled(cf_status, Style::default().fg(cf_color)),
    ])));

    // ClaudeFlow gRPC row
    let grpc_color = if app.claude_flow_grpc_alive { theme.success } else { theme.error };
    let grpc_status = if app.claude_flow_grpc_alive {
        "\u{25cf} alive  reflection-only (no custom services)"
    } else {
        "\u{25cb} unreachable (localhost:50051)"
    };
    servers.push(ListItem::new(Line::from(vec![
        Span::styled(
            format!(" {:20} ", "ClaudeFlow gRPC"),
            Style::default().fg(theme.accent).add_modifier(Modifier::BOLD),
        ),
        Span::styled("[gRPC] ", Style::default().fg(theme.text_dim)),
        Span::styled(grpc_status, Style::default().fg(grpc_color)),
    ])));

    // Layout: list + optional input at bottom
    let (list_area, input_area) = if app.ui.modal_input_active {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(0), Constraint::Length(3)])
            .split(area);
        (chunks[0], Some(chunks[1]))
    } else {
        (area, None)
    };

    let hint = if app.ui.modal_input_active {
        " Enter: confirm  Esc: cancel  format: [name] url "
    } else {
        " Enter: connect/disconnect   n: add new SSE server "
    };

    let block = Block::default()
        .title(Span::styled(hint, Style::default().fg(theme.text_dim)))
        .borders(Borders::TOP);

    let mut state = ListState::default();
    state.select(Some(app.ui.modal_selected.min(servers.len().saturating_sub(1))));

    let list = List::new(servers)
        .block(block)
        .highlight_style(Style::default().fg(theme.accent).add_modifier(Modifier::BOLD))
        .highlight_symbol("\u{25b6} ");

    f.render_stateful_widget(list, list_area, &mut state);

    // Input field for adding new MCP server
    if let Some(inp_area) = input_area {
        let input_block = Block::default()
            .title(Span::styled(
                " Add SSE server — enter: \"name http://host:port/sse\" or just URL ",
                Style::default().fg(theme.accent),
            ))
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.accent));

        let input_text = format!("{}\u{2588}", app.ui.modal_input);
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                input_text,
                Style::default().fg(theme.text),
            ))).block(input_block),
            inp_area,
        );
    }
}

fn render_agents(f: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let all_agents: Vec<_> = app.agent_pool.sorted_by_kind();
    let agents: Vec<ListItem> = all_agents.iter().map(|a| {
        let status = a.status.label();
        let status_color = theme.agent_status_indicator(status).1;
        let cost = a.token_usage.estimated_cost_usd();
        let tokens = a.token_usage.output_tokens;
        // Show current task title if running
        let extra = match &a.status {
            crate::agent::AgentStatus::Running { task_id, .. } => {
                app.active_tasks.get(task_id)
                    .map(|t| format!("  \u{25b8} {}", t.title.chars().take(20).collect::<String>()))
                    .unwrap_or_default()
            }
            _ => format!("  {}t  ${:.4}  \u{2713}{}", tokens, cost, a.tasks_completed),
        };
        ListItem::new(Line::from(vec![
            Span::styled(
                format!(" {:16}", a.name().chars().take(16).collect::<String>()),
                Style::default().fg(theme.text).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(" {:10}", status),
                Style::default().fg(status_color),
            ),
            Span::styled(extra, Style::default().fg(theme.text_dim)),
        ]))
    }).collect();

    let hint = if all_agents.get(app.ui.modal_selected)
        .map(|a| matches!(a.status, crate::agent::AgentStatus::Running { .. }))
        .unwrap_or(false)
    {
        " Enter: view output "
    } else {
        " \u{2191}\u{2193}: select  Enter: view output "
    };

    let block = Block::default()
        .title(Span::styled(
            format!(" {} agents  max parallel: {}    {}", agents.len(), app.agent_pool.capacity(), hint),
            Style::default().fg(theme.text_dim),
        ))
        .borders(Borders::TOP);

    let mut state = ListState::default();
    state.select(Some(app.ui.modal_selected.min(agents.len().saturating_sub(1))));

    let list = List::new(agents)
        .block(block)
        .highlight_style(Style::default().fg(theme.accent).add_modifier(Modifier::BOLD))
        .highlight_symbol("\u{25b6} ");
    f.render_stateful_widget(list, area, &mut state);
}

fn render_about(f: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let total_cost = app.agent_pool.total_cost_usd();
    let done = app.done_tasks.len();
    let skills = app.skill_registry.count();
    let mcp_connected = app.mcp_registry.connected_count();

    let lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("  Agent Orchestrator ", Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)),
            Span::styled(format!("v{}", env!("CARGO_PKG_VERSION")), Style::default().fg(theme.text_dim)),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::styled("  Tasks completed   ", Style::default().fg(theme.text_dim)),
            Span::styled(done.to_string(), Style::default().fg(theme.text)),
        ]),
        Line::from(vec![
            Span::styled("  Total cost        ", Style::default().fg(theme.text_dim)),
            Span::styled(format!("${:.4}", total_cost), Style::default().fg(theme.success)),
        ]),
        Line::from(vec![
            Span::styled("  MCP connected     ", Style::default().fg(theme.text_dim)),
            Span::styled(mcp_connected.to_string(), Style::default().fg(theme.text)),
        ]),
        Line::from(vec![
            Span::styled("  Skills loaded     ", Style::default().fg(theme.text_dim)),
            Span::styled(skills.to_string(), Style::default().fg(theme.text)),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::styled("  Web dashboard     ", Style::default().fg(theme.text_dim)),
            Span::styled("http://127.0.0.1:7700", Style::default().fg(theme.accent)),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::styled("  Shortcuts", Style::default().fg(theme.text).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(vec![Span::styled("  Tab          cycle agents in command bar", Style::default().fg(theme.text_dim))]),
        Line::from(vec![Span::styled("  ^Tab         cycle panels", Style::default().fg(theme.text_dim))]),
        Line::from(vec![Span::styled("  ^X           cancel running task (SIGTERM)", Style::default().fg(theme.text_dim))]),
        Line::from(vec![Span::styled("  ^,  or  ?    open settings", Style::default().fg(theme.text_dim))]),
        Line::from(vec![Span::styled("  Esc          close modal / clear input", Style::default().fg(theme.text_dim))]),
        Line::from(vec![Span::styled("  ^Q           quit", Style::default().fg(theme.text_dim))]),
    ];

    f.render_widget(Paragraph::new(lines), area);
}
