pub mod panels;
pub mod state;
pub mod theme;

#[cfg(test)]
mod render_tests;

pub use state::UiState;
pub use theme::Theme;

use ratatui::Frame;
use crate::app::App;

pub fn render(f: &mut Frame, app: &App) {
    use ratatui::layout::{Constraint, Direction, Layout};

    let area = f.area();
    let theme = Theme::default();

    // Main layout: top bar + content + status bar
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),  // title bar
            Constraint::Min(0),     // content
            Constraint::Length(5),  // command bar
        ])
        .split(area);

    panels::title::render(f, chunks[0], app, &theme);

    // Content: agents | tasks | output
    let content_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(20),  // agent panel
            Constraint::Min(38),     // task kanban (grows)
            Constraint::Min(0),      // output panel
        ])
        .split(chunks[1]);

    panels::agents::render(f, content_chunks[0], app, &theme);
    panels::tasks::render(f, content_chunks[1], app, &theme);
    panels::output::render(f, content_chunks[2], app, &theme);

    // Bottom: command + status
    panels::command::render(f, chunks[2], app, &theme);

    // Render modal on top if open
    if app.ui.modal_open {
        panels::modal::render(f, app, &theme);
    }
}
