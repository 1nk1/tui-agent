use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem},
};

use crate::app::App;
use crate::task::TaskStatus;
use crate::ui::{state::FocusPanel, Theme};

pub fn render(f: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let focused = app.ui.focus == FocusPanel::Tasks;

    let block = Block::default()
        .title(Span::styled(
            format!(
                " Tasks  p:{} r:{} d:{} ",
                app.task_queue.pending_count(),
                app.active_tasks.len(),
                app.done_tasks.len(),
            ),
            theme.title_style(),
        ))
        .borders(Borders::ALL)
        .border_style(theme.border_style(focused));

    let inner = block.inner(area);
    f.render_widget(block, area);

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(34),
            Constraint::Percentage(33),
            Constraint::Percentage(33),
        ])
        .split(inner);

    render_column(f, cols[0], "PENDING", &pending_items(app, theme), theme, false);
    render_column(f, cols[1], "RUNNING", &running_items(app, theme), theme, true);
    render_column(f, cols[2], "DONE", &done_items(app, theme), theme, false);
}

fn render_column(f: &mut Frame, area: Rect, label: &str, items: &[ListItem], theme: &Theme, active: bool) {
    let color = if active { theme.running } else { theme.text_dim };
    let block = Block::default()
        .title(Span::styled(
            format!(" {} ", label),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::LEFT);

    let list = List::new(items.to_vec()).block(block);
    f.render_widget(list, area);
}

fn agent_abbr(kind: &crate::agent::AgentKind) -> String {
    match kind {
        crate::agent::AgentKind::CoderAgent => "cdr".into(),
        crate::agent::AgentKind::TestEngineer => "tst".into(),
        crate::agent::AgentKind::BugProphet => "bug".into(),
        crate::agent::AgentKind::CodeReviewer => "rev".into(),
        crate::agent::AgentKind::ContextScout => "sct".into(),
        crate::agent::AgentKind::DocWriter => "doc".into(),
        crate::agent::AgentKind::QAArchitect => "qa ".into(),
        crate::agent::AgentKind::KnowledgeKeeper => "knw".into(),
        crate::agent::AgentKind::ForgeAgent => "frg".into(),
        crate::agent::AgentKind::SageAgent => "sge".into(),
        crate::agent::AgentKind::MuseAgent => "mus".into(),
        crate::agent::AgentKind::ClaudeFlowArchitect => "cf:a".into(),
        crate::agent::AgentKind::ClaudeFlowCoder => "cf:c".into(),
        crate::agent::AgentKind::ClaudeFlowResearcher => "cf:r".into(),
        crate::agent::AgentKind::BmadAnalyst => "mary".into(),
        crate::agent::AgentKind::BmadPm => "john".into(),
        crate::agent::AgentKind::BmadUx => "slly".into(),
        crate::agent::AgentKind::BmadArchitect => "wnsn".into(),
        crate::agent::AgentKind::BmadDev => "amla".into(),
        crate::agent::AgentKind::BmadWriter => "page".into(),
        crate::agent::AgentKind::Custom(name) => name.chars().take(4).collect(),
        _ => "???".into(),
    }
}

fn pending_items<'a>(app: &App, theme: &'a Theme) -> Vec<ListItem<'a>> {
    app.task_queue.pending_tasks().iter().map(|t| {
        let prio_color = match t.priority {
            crate::task::Priority::Critical => theme.error,
            crate::task::Priority::High => theme.warning,
            _ => theme.text_dim,
        };
        let agent_short = agent_abbr(&t.agent_kind);
        ListItem::new(Line::from(vec![
            Span::styled("  \u{25cb} ", Style::default().fg(prio_color)),
            Span::styled(
                format!("[{}] ", agent_short),
                Style::default().fg(theme.text_dim),
            ),
            Span::styled(
                truncate(&t.title, 12),
                Style::default().fg(theme.text),
            ),
        ]))
    }).collect()
}

const SPINNER: &[&str] = &["\u{280b}","\u{2819}","\u{2838}","\u{283c}","\u{2834}","\u{2826}","\u{2827}","\u{2807}","\u{280f}","\u{280b}"];

fn running_items<'a>(app: &App, theme: &'a Theme) -> Vec<ListItem<'a>> {
    let spin_char = SPINNER[app.ui.tick_count as usize % SPINNER.len()];

    let mut items: Vec<ListItem<'a>> = app.active_tasks.values().map(|t| {
        let elapsed = match &t.status {
            TaskStatus::Running { started_at, .. } => {
                (chrono::Utc::now() - *started_at).num_seconds()
            }
            _ => 0,
        };

        // Get token count from session
        let tokens = app.session_mgr.get(t.id)
            .map(|s| s.usage().output_tokens)
            .unwrap_or(0);

        let token_str = if tokens > 0 {
            format!(" {}t", tokens)
        } else {
            String::new()
        };

        let session = app.session_mgr.get(t.id);
        let tools = session.map(|s| s.tool_calls().len()).unwrap_or(0);
        let tools_str = if tools > 0 { format!(" {}\u{1f527}", tools) } else { String::new() };
        let last_tool = session
            .and_then(|s| s.last_tool.as_deref())
            .map(|n| format!(" \u{25b8}{}", n.chars().take(6).collect::<String>()))
            .unwrap_or_default();

        let spin = spin_char.to_string();
        ListItem::new(Line::from(vec![
            Span::styled(format!("  {} ", spin), Style::default().fg(theme.running)),
            Span::styled(
                truncate(&t.title, 9),
                Style::default().fg(theme.text).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(" {}s{}{}{}", elapsed, token_str, tools_str, last_tool),
                Style::default().fg(theme.text_dim),
            ),
        ]))
    }).collect();

    items.sort_by_key(|_| 0u8); // stable order
    items
}

fn done_items<'a>(app: &App, theme: &'a Theme) -> Vec<ListItem<'a>> {
    let selected_id = app.ui.selected_done_id;
    app.done_tasks.iter().rev().take(12).map(|t| {
        let (icon, color) = match &t.status {
            TaskStatus::Completed { .. } => ("\u{2713}", theme.success),
            TaskStatus::Failed { .. } => ("\u{2717}", theme.error),
            _ => ("\u{00b7}", theme.text_dim),
        };
        let agent_short = agent_abbr(&t.agent_kind);
        let is_selected = selected_id == Some(t.id);

        let duration = match &t.status {
            TaskStatus::Completed { finished_at } | TaskStatus::Failed { finished_at, .. } => {
                let dur = (*finished_at - t.created_at).num_seconds();
                if dur > 60 {
                    format!(" {}m{}s", dur / 60, dur % 60)
                } else {
                    format!(" {}s", dur)
                }
            }
            _ => String::new(),
        };

        let prefix = if is_selected { "▶" } else { " " };
        let title_style = if is_selected {
            Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.text_dim)
        };

        ListItem::new(Line::from(vec![
            Span::styled(format!("{} {} ", prefix, icon), Style::default().fg(color)),
            Span::styled(truncate(&t.title, 9), title_style),
            Span::styled(
                format!(" [{}]{}", agent_short, duration),
                Style::default().fg(theme.text_dim).add_modifier(Modifier::DIM),
            ),
        ]))
    }).collect()
}

fn truncate(s: &str, max: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max {
        chars.iter().collect()
    } else {
        let mut r: String = chars[..max - 1].iter().collect();
        r.push('\u{2026}');
        r
    }
}
