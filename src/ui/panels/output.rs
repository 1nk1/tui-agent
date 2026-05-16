use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, Tabs, Wrap},
};

use crate::app::App;
use crate::ui::{state::FocusPanel, Theme};

pub fn render(f: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let focused = app.ui.focus == FocusPanel::Output;
    let active_ids = app.session_mgr.active_task_ids();

    if active_ids.is_empty() {
        let done_id = app.ui.selected_done_id
            .filter(|id| app.session_mgr.get(*id).is_some())
            .or_else(|| app.session_mgr.last_finished_id());
        if let Some(id) = done_id {
            render_task_output(f, area, app, theme, focused, id, true);
        } else {
            render_logs(f, area, app, theme, focused);
        }
        return;
    }

    // If user pinned a done task, show it
    if let Some(done_id) = app.ui.selected_done_id {
        if app.session_mgr.get(done_id).is_some() && !active_ids.contains(&done_id) {
            render_task_output(f, area, app, theme, focused, done_id, true);
            return;
        }
    }

    // Tab bar when multiple tasks running
    let output_area = if active_ids.len() > 1 {
        let c = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(2), Constraint::Min(0)])
            .split(area);
        render_tabs(f, c[0], app, theme, &active_ids);
        c[1]
    } else {
        area
    };

    let selected_id = app.ui.active_task_tab
        .filter(|id| active_ids.contains(id))
        .or_else(|| active_ids.first().copied());

    if let Some(task_id) = selected_id {
        render_task_output(f, output_area, app, theme, focused, task_id, false);
    }
}

fn render_task_output(
    f: &mut Frame,
    area: Rect,
    app: &App,
    theme: &Theme,
    focused: bool,
    task_id: uuid::Uuid,
    is_done: bool,
) {
    let Some(session) = app.session_mgr.get(task_id) else { return };

    let task_title = app.active_tasks.get(&task_id)
        .map(|t| t.title.clone())
        .or_else(|| app.done_tasks.iter().find(|t| t.id == task_id).map(|t| t.title.clone()))
        .unwrap_or_else(|| task_id.to_string()[..8].to_string());

    let cost = session.usage().estimated_cost_usd();
    let tokens = session.usage().output_tokens;
    let tools = session.tool_calls().len();

    let text = session.full_text();

    // Wrap lines to fit the available width (leave 2 for borders + 1 for scrollbar)
    let wrap_width = area.width.saturating_sub(3) as usize;
    let all_lines: Vec<Line> = text.lines()
        .flat_map(|l| wrap_line(l, wrap_width, theme))
        .collect();

    let total_lines = all_lines.len();
    let visible_lines = area.height.saturating_sub(2) as usize; // minus borders

    // output_scroll = lines from bottom (0 = auto-follow newest content)
    let max_scroll = total_lines.saturating_sub(visible_lines);
    let lines_from_bottom = app.ui.output_scroll.min(max_scroll);
    let scroll_top = (max_scroll - lines_from_bottom) as u16;

    let at_bottom = lines_from_bottom == 0;
    let status_marker = if is_done { " ✓ DONE" } else { " ● LIVE" };
    let scroll_hint = if !at_bottom {
        format!("  [{}/{}↑]  ↑↓ PgUp PgDn ", total_lines - lines_from_bottom, total_lines)
    } else if total_lines > visible_lines {
        format!("  [end/{} lines]  ↑ to scroll ", total_lines)
    } else {
        String::new()
    };

    let title = format!(
        "{} {}  │ {}t  ${:.4}  {} tools{}",
        status_marker,
        task_title.chars().take(24).collect::<String>(),
        tokens, cost, tools,
        scroll_hint,
    );

    let block = Block::default()
        .title(Span::styled(title, if is_done {
            Style::default().fg(theme.success).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.running).add_modifier(Modifier::BOLD)
        }))
        .borders(Borders::ALL)
        .border_style(theme.border_style(focused));

    let inner = block.inner(area);
    f.render_widget(block, area);

    // Reserve right column for scrollbar
    let content_area = Rect {
        width: inner.width.saturating_sub(1),
        ..inner
    };
    let scrollbar_area = Rect {
        x: inner.x + inner.width.saturating_sub(1),
        width: 1,
        ..inner
    };

    f.render_widget(
        Paragraph::new(all_lines).scroll((scroll_top, 0)),
        content_area,
    );

    // Scrollbar
    if total_lines > visible_lines {
        let mut sb_state = ScrollbarState::new(max_scroll).position(scroll_top as usize);
        f.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(Some("▲"))
                .end_symbol(Some("▼"))
                .track_symbol(Some("│"))
                .thumb_symbol("█"),
            scrollbar_area,
            &mut sb_state,
        );
    }
}

/// Wrap a single raw line into multiple display Lines, applying markdown styling.
pub(crate) fn wrap_line<'a>(raw: &'a str, width: usize, theme: &Theme) -> Vec<Line<'a>> {
    let styled = style_line(raw, theme);
    if width == 0 || raw.len() <= width {
        return vec![styled];
    }
    // For long lines, split into chunks of `width` chars (simple word-wrap via Paragraph is
    // handled at widget level; here we just return one line and let Wrap handle it)
    vec![styled]
}

/// Apply markdown-aware colour styling to a line.
pub(crate) fn style_line<'a>(line: &'a str, theme: &Theme) -> Line<'a> {
    let trimmed = line.trim_start();

    // Separator / horizontal rule
    if trimmed.starts_with("---") || trimmed.starts_with("===") || trimmed.starts_with("───") || trimmed.starts_with("━━━") {
        return Line::from(Span::styled(line, Style::default().fg(theme.text_dim).add_modifier(Modifier::DIM)));
    }

    // H1
    if trimmed.starts_with("# ") {
        return Line::from(Span::styled(line, Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)));
    }
    // H2
    if trimmed.starts_with("## ") {
        return Line::from(Span::styled(line, Style::default().fg(theme.accent)));
    }
    // H3
    if trimmed.starts_with("### ") {
        return Line::from(Span::styled(line, Style::default().fg(theme.text).add_modifier(Modifier::BOLD)));
    }
    // H4+
    if trimmed.starts_with("#### ") || trimmed.starts_with("##### ") {
        return Line::from(Span::styled(line, Style::default().fg(theme.text_dim).add_modifier(Modifier::BOLD)));
    }

    // Table row
    if trimmed.starts_with('|') {
        let is_separator = trimmed.chars().all(|c| c == '|' || c == '-' || c == ':' || c == ' ');
        if is_separator {
            return Line::from(Span::styled(line, Style::default().fg(theme.text_dim).add_modifier(Modifier::DIM)));
        }
        return Line::from(Span::styled(line, Style::default().fg(theme.text)));
    }

    // Bullet / numbered list
    if trimmed.starts_with("- ") || trimmed.starts_with("* ") || trimmed.starts_with("+ ") {
        return Line::from(vec![
            Span::styled(
                &line[..line.len() - trimmed.len() + 2],
                Style::default().fg(theme.accent),
            ),
            Span::styled(&trimmed[2..], Style::default().fg(theme.text)),
        ]);
    }
    if trimmed.len() > 2 {
        let maybe_num = trimmed.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false);
        if maybe_num && trimmed.contains(". ") {
            return Line::from(Span::styled(line, Style::default().fg(theme.text)));
        }
    }

    // Code block fence
    if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
        return Line::from(Span::styled(line, Style::default().fg(theme.text_dim).add_modifier(Modifier::DIM)));
    }

    // [ClaudeFlow] / [tool:] / [stderr] prefixed lines
    if line.starts_with("[ClaudeFlow]") {
        return Line::from(vec![
            Span::styled("[ClaudeFlow] ", Style::default().fg(theme.accent).add_modifier(Modifier::DIM)),
            Span::styled(&line[12..], Style::default().fg(theme.text_dim)),
        ]);
    }
    if line.starts_with("[tool:") || line.starts_with("[tool ") {
        return Line::from(Span::styled(line, Style::default().fg(theme.accent).add_modifier(Modifier::DIM)));
    }
    if line.starts_with("[stderr]") {
        return Line::from(Span::styled(line, Style::default().fg(theme.error)));
    }

    // Success / error markers
    if line.contains(" ✓ ") || line.starts_with("✓") {
        return Line::from(Span::styled(line, Style::default().fg(theme.success)));
    }
    if line.contains(" ✗ ") || line.starts_with("✗") || line.contains("FAILED") || line.contains("ERROR") {
        return Line::from(Span::styled(line, Style::default().fg(theme.error)));
    }
    if line.contains("WARNING") || line.contains("WARN") {
        return Line::from(Span::styled(line, Style::default().fg(theme.warning)));
    }

    // Cost / token lines
    if line.contains("$0.") || line.contains("tokens") || line.contains("cost:") {
        return Line::from(Span::styled(line, Style::default().fg(theme.success).add_modifier(Modifier::DIM)));
    }

    // Dim metadata lines starting with [
    if trimmed.starts_with('[') && trimmed.contains(']') && trimmed.len() < 60 {
        return Line::from(Span::styled(line, Style::default().fg(theme.text_dim)));
    }

    // Empty line
    if trimmed.is_empty() {
        return Line::from("");
    }

    // Default: normal text
    Line::from(Span::styled(line, Style::default().fg(theme.text)))
}

fn render_tabs(f: &mut Frame, area: Rect, app: &App, theme: &Theme, ids: &[uuid::Uuid]) {
    let titles: Vec<Line> = ids.iter().map(|id| {
        let name = app.active_tasks.get(id)
            .map(|t| t.title.chars().take(14).collect::<String>())
            .unwrap_or_else(|| id.to_string()[..8].to_string());
        Line::from(name)
    }).collect();

    let selected = ids.iter().position(|id| Some(*id) == app.ui.active_task_tab).unwrap_or(0);

    let tabs = Tabs::new(titles)
        .select(selected)
        .highlight_style(Style::default().fg(theme.accent).add_modifier(Modifier::BOLD))
        .divider("|");

    f.render_widget(tabs, area);
}

fn render_logs(f: &mut Frame, area: Rect, app: &App, theme: &Theme, focused: bool) {
    let block = Block::default()
        .title(Span::styled(
            format!(" Logs  [{} entries] ", app.log_buffer.len()),
            theme.title_style(),
        ))
        .borders(Borders::ALL)
        .border_style(theme.border_style(focused));

    let inner = block.inner(area);
    f.render_widget(block, area);

    let visible = inner.height as usize;
    let total = app.log_buffer.len();
    let skip = total.saturating_sub(visible + app.ui.output_scroll);

    let log_lines: Vec<Line> = app.log_buffer.iter()
        .skip(skip)
        .take(visible)
        .map(|line| {
            let color = if line.contains('✓') || line.contains("done") || line.contains("connected") || line.contains("ready") {
                theme.success
            } else if line.contains('▶') || line.contains("pid=") || line.contains("LIVE") {
                theme.running
            } else if line.contains("MCP failed") || line.contains("MCP connecting") {
                theme.text_dim
            } else if line.contains('✗') || line.contains("not found") {
                theme.error
            } else if line.contains("MCP") || line.contains("ClaudeFlow") {
                theme.accent
            } else if line.contains("WARN") || line.contains("timeout") || line.contains("error") || line.contains("failed") {
                theme.warning
            } else {
                theme.text_dim
            };
            Line::from(Span::styled(line.as_str(), Style::default().fg(color)))
        })
        .collect();

    // When logs are few, prepend a usage hint so the panel looks alive
    let lines = if total < 4 && visible > total + 2 {
        let mut all = vec![
            Line::from(Span::styled(
                " \u{25c8}  Agent Orchestrator  \u{2014}  type a task below and press Enter",
                Style::default().fg(theme.accent).add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(
                "    Tab \u{2192} switch agent   ?\u{2192} help   Ctrl+, \u{2192} settings   Ctrl+Q \u{2192} quit",
                Style::default().fg(theme.text_dim),
            )),
            Line::from(""),
        ];
        all.extend(log_lines);
        all
    } else {
        log_lines
    };

    f.render_widget(Paragraph::new(lines), inner);
}
