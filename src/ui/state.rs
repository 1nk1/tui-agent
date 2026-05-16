use uuid::Uuid;

pub const AGENT_KINDS: &[(&str, &str)] = &[
    ("coder",     "Coder"),
    ("test",      "Test"),
    ("bug",       "Bug"),
    ("scout",     "Scout"),
    ("doc",       "Doc"),
    ("qa",        "QA"),
    ("keeper",    "Keeper"),
    ("forge",     "Forge"),
    ("sage",      "Sage"),
    ("muse",      "Muse"),
    ("cf-arch",   "CF:Arch"),
    ("cf-code",   "CF:Code"),
    ("cf-res",    "CF:Res"),
    ("bmad-ba",   "Mary(BA)"),
    ("bmad-pm",   "John(PM)"),
    ("bmad-ux",   "Sally(UX)"),
    ("bmad-arch", "Winston"),
    ("bmad-dev",  "Amelia"),
    ("bmad-doc",  "Paige"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FocusPanel {
    Agents,
    Tasks,
    Output,
    Command,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Insert,
    VoiceListening,
}

#[derive(Debug)]
pub struct UiState {
    pub focus: FocusPanel,
    pub mode: Mode,
    pub command_input: String,
    pub selected_agent: usize,
    pub selected_task: usize,
    pub output_scroll: usize,
    pub active_task_tab: Option<Uuid>,
    pub show_help: bool,
    pub show_mcp: bool,
    pub show_skills: bool,
    pub voice_listening: bool,
    pub command_agent: usize,
    pub tick_count: u32,
    pub modal_open: bool,
    pub modal_tab: usize,
    pub modal_selected: usize,
    /// Task selected in DONE column for output viewing
    pub selected_done_id: Option<Uuid>,
    /// Input field inside modal (e.g. add MCP URL)
    pub modal_input: String,
    pub modal_input_active: bool,
}

impl UiState {
    pub fn new() -> Self {
        Self {
            focus: FocusPanel::Command,
            mode: Mode::Insert,
            command_input: String::new(),
            selected_agent: 0,
            selected_task: 0,
            output_scroll: 0,
            active_task_tab: None,
            show_help: false,
            show_mcp: false,
            show_skills: false,
            voice_listening: false,
            command_agent: 0,
            tick_count: 0,
            modal_open: false,
            modal_tab: 0,
            modal_selected: 0,
            selected_done_id: None,
            modal_input: String::new(),
            modal_input_active: false,
        }
    }

    pub fn is_inserting(&self) -> bool {
        self.mode == Mode::Insert && self.focus == FocusPanel::Command
    }

    pub fn toggle_voice(&mut self) {
        self.voice_listening = !self.voice_listening;
        if self.voice_listening {
            self.mode = Mode::VoiceListening;
        } else {
            self.mode = Mode::Insert;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_state() {
        let state = UiState::new();
        assert_eq!(state.focus, FocusPanel::Command);
        assert_eq!(state.mode, Mode::Insert);
        assert_eq!(state.command_agent, 0);
        assert_eq!(state.output_scroll, 0);
    }

    #[test]
    fn toggle_voice_twice() {
        let mut state = UiState::new();
        state.toggle_voice();
        assert_eq!(state.mode, Mode::VoiceListening, "first toggle should enter VoiceListening mode");
        state.toggle_voice();
        assert_eq!(state.mode, Mode::Insert, "second toggle should return to Insert mode");
    }

    #[test]
    fn agent_kinds_coverage() {
        assert_eq!(AGENT_KINDS.len(), 19, "AGENT_KINDS should have exactly 19 entries");

        let ids: Vec<&str> = AGENT_KINDS.iter().map(|(id, _)| *id).collect();
        let mut unique_ids = ids.clone();
        unique_ids.dedup();
        // Sort both to detect duplicates regardless of order
        let mut sorted_ids = ids.clone();
        sorted_ids.sort_unstable();
        let original_len = sorted_ids.len();
        sorted_ids.dedup();
        assert_eq!(sorted_ids.len(), original_len, "all AGENT_KINDS ids should be unique");

        for (_id, label) in AGENT_KINDS {
            assert!(!label.is_empty(), "every AGENT_KINDS label should be non-empty");
        }
    }
}
