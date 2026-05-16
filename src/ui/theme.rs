use ratatui::style::{Color, Modifier, Style};

pub struct Theme {
    pub bg: Color,
    pub surface: Color,
    pub border: Color,
    pub border_focused: Color,
    pub text: Color,
    pub text_dim: Color,
    pub accent: Color,
    pub success: Color,
    pub warning: Color,
    pub error: Color,
    pub running: Color,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            bg: Color::Rgb(15, 15, 20),
            surface: Color::Rgb(25, 25, 35),
            border: Color::Rgb(60, 60, 80),
            border_focused: Color::Rgb(100, 120, 200),
            text: Color::Rgb(220, 220, 235),
            text_dim: Color::Rgb(120, 120, 140),
            accent: Color::Rgb(120, 160, 255),
            success: Color::Rgb(80, 200, 120),
            warning: Color::Rgb(240, 180, 60),
            error: Color::Rgb(240, 80, 80),
            running: Color::Rgb(80, 180, 240),
        }
    }
}

impl Theme {
    pub fn border_style(&self, focused: bool) -> Style {
        if focused {
            Style::default().fg(self.border_focused)
        } else {
            Style::default().fg(self.border)
        }
    }

    pub fn title_style(&self) -> Style {
        Style::default().fg(self.accent).add_modifier(Modifier::BOLD)
    }

    pub fn status_style(&self, status: &str) -> Style {
        let color = match status {
            "running" => self.running,
            "done" | "completed" => self.success,
            "failed" | "error" => self.error,
            "queued" | "pending" => self.warning,
            _ => self.text_dim,
        };
        Style::default().fg(color)
    }

    pub fn agent_status_indicator(&self, status: &str) -> (&str, Color) {
        match status {
            "running" => ("●", self.running),
            "idle" => ("○", self.text_dim),
            "error" => ("✗", self.error),
            _ => ("·", self.text_dim),
        }
    }
}
