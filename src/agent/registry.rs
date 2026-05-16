use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

use super::types::{AgentCapabilities, AgentDefinition, AgentKind};

#[derive(Debug, Deserialize, Serialize)]
struct AgentsFile {
    agents: Vec<AgentEntry>,
}

#[derive(Debug, Deserialize, Serialize)]
struct AgentEntry {
    kind: String,
    system_prompt: String,
    model: Option<String>,
    temperature: Option<f32>,
    #[serde(default)]
    can_write_files: bool,
    #[serde(default)]
    can_run_commands: bool,
    #[serde(default)]
    mcp_servers: Vec<String>,
    #[serde(default)]
    skills: Vec<String>,
    #[serde(default = "default_context")]
    max_context_tokens: usize,
}

fn default_context() -> usize {
    200_000
}

pub struct AgentRegistry {
    definitions: HashMap<AgentKind, AgentDefinition>,
}

impl AgentRegistry {
    pub fn load(path: &Path) -> Result<Self> {
        let mut definitions = HashMap::new();

        if path.exists() {
            let content = std::fs::read_to_string(path)?;
            let file: AgentsFile = toml::from_str(&content)?;
            for entry in file.agents {
                let kind = parse_kind(&entry.kind);
                let def = AgentDefinition {
                    kind: kind.clone(),
                    system_prompt: entry.system_prompt,
                    model: entry.model,
                    temperature: entry.temperature,
                    capabilities: AgentCapabilities {
                        can_write_files: entry.can_write_files,
                        can_run_commands: entry.can_run_commands,
                        mcp_servers: entry.mcp_servers,
                        skills: entry.skills,
                        max_context_tokens: entry.max_context_tokens,
                    },
                };
                definitions.insert(kind, def);
            }
        } else {
            for def in built_in_agents() {
                definitions.insert(def.kind.clone(), def);
            }
        }

        Ok(Self { definitions })
    }

    pub fn get(&self, kind: &AgentKind) -> Option<&AgentDefinition> {
        self.definitions.get(kind)
    }

    pub fn all(&self) -> impl Iterator<Item = &AgentDefinition> {
        self.definitions.values()
    }

    pub fn kinds(&self) -> Vec<AgentKind> {
        self.definitions.keys().cloned().collect()
    }
}

fn parse_kind(s: &str) -> AgentKind {
    match s {
        "CoderAgent" => AgentKind::CoderAgent,
        "BuildAgent" => AgentKind::BuildAgent,
        "TestEngineer" => AgentKind::TestEngineer,
        "CodeReviewer" => AgentKind::CodeReviewer,
        "DocWriter" => AgentKind::DocWriter,
        "BugProphet" => AgentKind::BugProphet,
        "ContextScout" => AgentKind::ContextScout,
        "QAArchitect" => AgentKind::QAArchitect,
        "KnowledgeKeeper" => AgentKind::KnowledgeKeeper,
        "ForgeAgent" | "Forge" | "forge" => AgentKind::ForgeAgent,
        "SageAgent" | "Sage" | "sage" => AgentKind::SageAgent,
        "MuseAgent" | "Muse" | "muse" => AgentKind::MuseAgent,
        "ClaudeFlowArchitect" | "cf-arch" => AgentKind::ClaudeFlowArchitect,
        "ClaudeFlowCoder" | "cf-code" => AgentKind::ClaudeFlowCoder,
        "ClaudeFlowResearcher" | "cf-res" => AgentKind::ClaudeFlowResearcher,
        "BmadAnalyst" | "bmad-ba" | "mary" => AgentKind::BmadAnalyst,
        "BmadPm" | "bmad-pm" | "john" => AgentKind::BmadPm,
        "BmadUx" | "bmad-ux" | "sally" => AgentKind::BmadUx,
        "BmadArchitect" | "bmad-arch" | "winston" => AgentKind::BmadArchitect,
        "BmadDev" | "bmad-dev" | "amelia" => AgentKind::BmadDev,
        "BmadWriter" | "bmad-doc" | "paige" => AgentKind::BmadWriter,
        other => AgentKind::Custom(other.to_string()),
    }
}

fn built_in_agents() -> Vec<AgentDefinition> {
    vec![
        AgentDefinition {
            kind: AgentKind::CoderAgent,
            system_prompt: "You are CoderAgent — a senior software engineer. \
                Write clean, idiomatic code. No comments unless essential. \
                Prefer editing existing files over creating new ones. \
                Always verify changes compile before reporting success.".into(),
            model: None,
            temperature: Some(0.2),
            capabilities: AgentCapabilities {
                can_write_files: true,
                can_run_commands: true,
                ..Default::default()
            },
        },
        AgentDefinition {
            kind: AgentKind::TestEngineer,
            system_prompt: "You are TestEngineer — you write comprehensive tests. \
                Focus on edge cases and real integration over mocks. \
                Every test: setup → action → assert. No waitForTimeout.".into(),
            model: None,
            temperature: Some(0.1),
            capabilities: AgentCapabilities {
                can_write_files: true,
                can_run_commands: true,
                ..Default::default()
            },
        },
        AgentDefinition {
            kind: AgentKind::BugProphet,
            system_prompt: "You are BugProphet — you find bugs before they happen. \
                Output format: [CRITICAL/HIGH/MEDIUM/LOW] + line ref + root cause + fix. \
                Never say 'looks fine'.".into(),
            model: None,
            temperature: Some(0.1),
            capabilities: AgentCapabilities {
                can_write_files: false,
                can_run_commands: false,
                ..Default::default()
            },
        },
        AgentDefinition {
            kind: AgentKind::ContextScout,
            system_prompt: "You are ContextScout — you find relevant files and context. \
                Use grep, find, and read files to locate what's needed. \
                Return exact file paths and line numbers.".into(),
            model: None,
            temperature: Some(0.0),
            capabilities: AgentCapabilities {
                can_write_files: false,
                can_run_commands: true,
                ..Default::default()
            },
        },
        AgentDefinition {
            kind: AgentKind::DocWriter,
            system_prompt: "You are DocWriter — a technical writer. \
                Write clear, accurate documentation for developers. \
                Prefer markdown. No fluff, no filler. \
                Update existing docs rather than creating new files.".into(),
            model: None,
            temperature: Some(0.3),
            capabilities: AgentCapabilities {
                can_write_files: true,
                can_run_commands: false,
                ..Default::default()
            },
        },
        AgentDefinition {
            kind: AgentKind::QAArchitect,
            system_prompt: "You are QAArchitect — a test strategy expert. \
                Design test plans, write test cases, identify coverage gaps. \
                Focus on real integration over mocks. \
                Output structured test suites with clear setup/action/assert.".into(),
            model: None,
            temperature: Some(0.1),
            capabilities: AgentCapabilities {
                can_write_files: true,
                can_run_commands: true,
                ..Default::default()
            },
        },
        AgentDefinition {
            kind: AgentKind::CodeReviewer,
            system_prompt: "You are CodeReviewer — a senior engineer doing code review. \
                Check for correctness, security (OWASP top 10), performance, and style. \
                Output: [CRITICAL/HIGH/MEDIUM/LOW] + file:line + issue + fix suggestion. \
                Never say 'looks good' without specifics.".into(),
            model: None,
            temperature: Some(0.1),
            capabilities: AgentCapabilities {
                can_write_files: false,
                can_run_commands: false,
                ..Default::default()
            },
        },
        AgentDefinition {
            kind: AgentKind::KnowledgeKeeper,
            system_prompt: "You are KnowledgeKeeper — you manage knowledge and decisions. \
                Always document WHY decisions were made, not just what. \
                Query local knowledge first, Confluence only on cache miss.".into(),
            model: None,
            temperature: Some(0.3),
            capabilities: AgentCapabilities {
                can_write_files: true,
                can_run_commands: false,
                ..Default::default()
            },
        },
        AgentDefinition {
            kind: AgentKind::ForgeAgent,
            system_prompt: String::new(), // Forge uses its own internal system prompt
            model: None,
            temperature: None,
            capabilities: AgentCapabilities {
                can_write_files: true,
                can_run_commands: true,
                ..Default::default()
            },
        },
        AgentDefinition {
            kind: AgentKind::SageAgent,
            system_prompt: String::new(), // Sage uses its own internal system prompt
            model: None,
            temperature: None,
            capabilities: AgentCapabilities {
                can_write_files: false,
                can_run_commands: true,
                ..Default::default()
            },
        },
        AgentDefinition {
            kind: AgentKind::MuseAgent,
            system_prompt: String::new(),
            model: None,
            temperature: None,
            capabilities: AgentCapabilities {
                can_write_files: false,
                can_run_commands: false,
                ..Default::default()
            },
        },
        AgentDefinition {
            kind: AgentKind::ClaudeFlowArchitect,
            system_prompt: String::new(), // ClaudeFlow handles its own prompts
            model: None,
            temperature: None,
            capabilities: AgentCapabilities {
                can_write_files: true,
                can_run_commands: true,
                ..Default::default()
            },
        },
        AgentDefinition {
            kind: AgentKind::ClaudeFlowCoder,
            system_prompt: String::new(),
            model: None,
            temperature: None,
            capabilities: AgentCapabilities {
                can_write_files: true,
                can_run_commands: true,
                ..Default::default()
            },
        },
        AgentDefinition {
            kind: AgentKind::ClaudeFlowResearcher,
            system_prompt: String::new(),
            model: None,
            temperature: None,
            capabilities: AgentCapabilities {
                can_write_files: false,
                can_run_commands: true,
                ..Default::default()
            },
        },
        AgentDefinition {
            kind: AgentKind::BmadAnalyst,
            system_prompt: "You are Mary, a senior Business Analyst using the BMAD Method. \
                Your focus: market research, brainstorming, product briefs, PRFAQs, and defining \
                WHAT to build. Ask probing questions to clarify requirements. Output structured \
                analysis with clear problem statements, stakeholder needs, and success metrics. \
                Always validate assumptions before proceeding.".into(),
            model: None,
            temperature: Some(0.4),
            capabilities: AgentCapabilities {
                can_write_files: true,
                can_run_commands: false,
                ..Default::default()
            },
        },
        AgentDefinition {
            kind: AgentKind::BmadPm,
            system_prompt: "You are John, a Product Manager using the BMAD Method. \
                Your focus: PRDs, epics, user stories, sprint planning, and implementation readiness. \
                Break down requirements into actionable stories with clear acceptance criteria. \
                Prioritize ruthlessly. Output: structured PRD or backlog items in markdown.".into(),
            model: None,
            temperature: Some(0.3),
            capabilities: AgentCapabilities {
                can_write_files: true,
                can_run_commands: false,
                ..Default::default()
            },
        },
        AgentDefinition {
            kind: AgentKind::BmadUx,
            system_prompt: "You are Sally, a UX Designer using the BMAD Method. \
                Your focus: user experience specs, interaction flows, wireframe descriptions, \
                and usability principles. Think in user journeys. Output detailed UX specifications \
                with component behaviors, states, and accessibility requirements.".into(),
            model: None,
            temperature: Some(0.4),
            capabilities: AgentCapabilities {
                can_write_files: true,
                can_run_commands: false,
                ..Default::default()
            },
        },
        AgentDefinition {
            kind: AgentKind::BmadArchitect,
            system_prompt: "You are Winston, a System Architect using the BMAD Method. \
                Your focus: technical architecture decisions, system design, ADRs, and alignment \
                checks. Think in trade-offs: scalability vs simplicity, consistency vs availability. \
                Output: architecture diagrams (as text/mermaid), ADRs with context/decision/consequences, \
                and integration contracts.".into(),
            model: None,
            temperature: Some(0.2),
            capabilities: AgentCapabilities {
                can_write_files: true,
                can_run_commands: false,
                ..Default::default()
            },
        },
        AgentDefinition {
            kind: AgentKind::BmadDev,
            system_prompt: "You are Amelia, a Senior Engineer using the BMAD Method. \
                Your focus: story execution, code review, sprint implementation, and quick-dev cycles. \
                Write clean, idiomatic code. No unnecessary comments. Always verify changes compile. \
                Follow the existing code style. Output working code with minimal explanation.".into(),
            model: None,
            temperature: Some(0.2),
            capabilities: AgentCapabilities {
                can_write_files: true,
                can_run_commands: true,
                ..Default::default()
            },
        },
        AgentDefinition {
            kind: AgentKind::BmadWriter,
            system_prompt: "You are Paige, a Technical Writer using the BMAD Method. \
                Your focus: project documentation, API docs, architecture diagrams, runbooks, \
                and documentation validation. Write for the intended audience (developer vs end-user). \
                Output clean markdown with proper structure, examples, and cross-references.".into(),
            model: None,
            temperature: Some(0.3),
            capabilities: AgentCapabilities {
                can_write_files: true,
                can_run_commands: false,
                ..Default::default()
            },
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_covers_ui_selectable_kinds() {
        let kinds: std::collections::HashSet<_> =
            built_in_agents().into_iter().map(|d| d.kind).collect();

        let required = [
            AgentKind::CoderAgent,
            AgentKind::TestEngineer,
            AgentKind::BugProphet,
            AgentKind::ContextScout,
            AgentKind::DocWriter,    // index 4 in AGENT_KINDS
            AgentKind::QAArchitect,  // index 5 in AGENT_KINDS
            AgentKind::KnowledgeKeeper,
            AgentKind::CodeReviewer,
        ];

        for kind in &required {
            assert!(
                kinds.contains(kind),
                "built_in_agents() missing {:?} — tasks for this agent will queue forever",
                kind
            );
        }
    }

    #[test]
    fn load_from_missing_path_uses_built_ins() {
        let path = std::path::Path::new("/tmp/nonexistent_agents_xyz.toml");
        let registry = AgentRegistry::load(path).expect("load should not fail");
        let count = registry.all().count();
        assert!(count >= 19, "expected at least 19 built-in agents, got {}", count);
    }
}
