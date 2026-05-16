use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};

use crate::app::App;
use crate::ui::{state::{FocusPanel, Mode, AGENT_KINDS}, Theme};

const HELP: &str = " Tab:agent  ↵:run  ^X:stop  ^Tab:panels  ?:menu  ^Q:quit ";

pub fn render(f: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let focused = app.ui.focus == FocusPanel::Command;

    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(0), Constraint::Length(46)])
        .split(area);

    render_input(f, chunks[0], app, theme, focused);
    render_statusbar(f, chunks[1], app, theme);
}

fn render_input(f: &mut Frame, area: Rect, app: &App, theme: &Theme, focused: bool) {
    let block = Block::default()
        .title(Span::styled(HELP, Style::default().fg(theme.text_dim)))
        .borders(Borders::ALL)
        .border_style(theme.border_style(focused));

    let inner = block.inner(area);
    f.render_widget(block, area);

    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
    ]).split(inner);

    // Row 1: agent selector
    // Left: static label (text only, no bg) showing current agent
    // Right: sliding chip window centered on selected, selected chip has bg highlight
    let active_idx = app.ui.command_agent;
    let active_label = AGENT_KINDS[active_idx].1;

    let badge = format!(" \u{25b6} {} \u{2502} ", active_label);
    let badge_w = badge.chars().count();

    // Build chip strings
    let chip_texts: Vec<String> = AGENT_KINDS.iter().enumerate().map(|(i, (_, label))| {
        if i == active_idx {
            format!(" \u{25c9} {} ", label)
        } else {
            format!(" \u{25cb} {} ", label)
        }
    }).collect();
    let chip_widths: Vec<usize> = chip_texts.iter().map(|t| t.chars().count()).collect();
    let total_w: usize = chip_widths.iter().sum();

    // Center selected chip in the strip
    let strip_w = (rows[0].width as usize).saturating_sub(badge_w);
    let start_offset = if total_w <= strip_w {
        0
    } else {
        let active_start: usize = chip_widths[..active_idx].iter().sum();
        let ideal = active_start.saturating_sub(strip_w / 2);
        ideal.min(total_w.saturating_sub(strip_w))
    };

    // Badge: accent text, no background
    let mut spans: Vec<Span> = vec![Span::styled(
        badge,
        Style::default().fg(theme.accent).add_modifier(Modifier::BOLD),
    )];

    let mut pos = 0usize;
    for (i, text) in chip_texts.iter().enumerate() {
        let w = chip_widths[i];
        let chip_end = pos + w;
        if chip_end > start_offset && pos < start_offset + strip_w {
            let style = if i == active_idx {
                // Selected chip: bg highlight
                Style::default()
                    .bg(theme.accent)
                    .fg(Color::Black)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme.text_dim)
            };
            spans.push(Span::styled(text.as_str(), style));
        }
        pos += w;
    }

    f.render_widget(Paragraph::new(Line::from(spans)), rows[0]);

    // Row 2: input
    let (prefix, prefix_color) = match app.ui.mode {
        Mode::VoiceListening => ("  MIC ", theme.error),
        Mode::Insert => ("  >>> ", theme.accent),
        Mode::Normal => ("  --- ", theme.text_dim),
    };

    let input_display = if app.ui.voice_listening {
        "  Listening for voice input…"
    } else {
        &app.ui.command_input
    };

    let cursor = if focused && !app.ui.voice_listening {
        Span::styled("█", Style::default().fg(theme.accent))
    } else {
        Span::raw("")
    };

    let input_line = Line::from(vec![
        Span::styled(
            prefix,
            Style::default().fg(prefix_color).add_modifier(Modifier::BOLD),
        ),
        Span::styled(input_display, Style::default().fg(theme.text)),
        cursor,
    ]);

    f.render_widget(Paragraph::new(input_line), rows[1]);
}

fn render_statusbar(f: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let mcp = app.mcp_registry.connected_count();
    let skills = app.skill_registry.count();
    let cost = app.agent_pool.total_cost_usd();
    let running = app.agent_pool.running_count();
    let pending = app.task_queue.pending_count();

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.border));

    let line = Line::from(vec![
        Span::styled(
            format!(" run:{} ", running),
            Style::default().fg(if running > 0 { theme.running } else { theme.text_dim }),
        ),
        Span::styled(
            format!("q:{} ", pending),
            Style::default().fg(if pending > 0 { theme.warning } else { theme.text_dim }),
        ),
        Span::styled(
            format!("mcp:{} ", mcp),
            Style::default().fg(if mcp > 0 { theme.success } else { theme.error }),
        ),
        Span::styled(
            format!("sk:{} ", skills),
            Style::default().fg(theme.text_dim),
        ),
        Span::styled(
            format!("${:.3}", cost),
            Style::default().fg(theme.text_dim),
        ),
    ]);

    f.render_widget(Paragraph::new(line).block(block), area);
}
