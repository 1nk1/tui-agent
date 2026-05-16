use anyhow::Result;
use std::path::{Path, PathBuf};

pub struct ObsidianVault {
    root: PathBuf,
}

impl ObsidianVault {
    pub fn open(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn read_note(&self, relative_path: &str) -> Result<String> {
        let path = self.root.join(relative_path);
        Ok(std::fs::read_to_string(&path)?)
    }

    pub fn write_note(&self, relative_path: &str, content: &str) -> Result<()> {
        let path = self.root.join(relative_path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, content)?;
        Ok(())
    }

    pub fn append_to_note(&self, relative_path: &str, content: &str) -> Result<()> {
        let path = self.root.join(relative_path);
        let existing = if path.exists() {
            std::fs::read_to_string(&path)?
        } else {
            String::new()
        };
        self.write_note(relative_path, &format!("{}\n{}", existing, content))
    }

    pub fn list_notes(&self, dir: &str) -> Result<Vec<PathBuf>> {
        let base = self.root.join(dir);
        if !base.exists() {
            return Ok(vec![]);
        }

        let mut notes = Vec::new();
        for entry in std::fs::read_dir(&base)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("md") {
                notes.push(path.strip_prefix(&self.root).unwrap_or(&path).to_path_buf());
            }
        }
        notes.sort();
        Ok(notes)
    }

    pub fn search_notes(&self, query: &str) -> Result<Vec<(PathBuf, Vec<usize>)>> {
        let q = query.to_lowercase();
        let mut results = Vec::new();

        self.walk_notes(&self.root, &q, &mut results)?;
        Ok(results)
    }

    fn walk_notes(&self, dir: &Path, query: &str, results: &mut Vec<(PathBuf, Vec<usize>)>) -> Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() && !path.file_name().map(|n| n.to_str().unwrap_or("").starts_with('.')).unwrap_or(false) {
                self.walk_notes(&path, query, results)?;
            } else if path.extension().and_then(|e| e.to_str()) == Some("md") {
                if let Ok(content) = std::fs::read_to_string(&path) {
                    let matching_lines: Vec<usize> = content.lines()
                        .enumerate()
                        .filter(|(_, l)| l.to_lowercase().contains(query))
                        .map(|(i, _)| i + 1)
                        .collect();
                    if !matching_lines.is_empty() {
                        let rel = path.strip_prefix(&self.root).unwrap_or(&path).to_path_buf();
                        results.push((rel, matching_lines));
                    }
                }
            }
        }
        Ok(())
    }

    pub fn write_agent_output(&self, task_title: &str, agent: &str, content: &str) -> Result<PathBuf> {
        let ts = chrono::Utc::now().format("%Y-%m-%d");
        let safe_title = task_title.chars().take(40)
            .map(|c| if c.is_alphanumeric() || c == ' ' { c } else { '-' })
            .collect::<String>()
            .replace(' ', "-");
        let path = format!("agent-outputs/{ts}-{agent}-{safe_title}.md");
        let note = format!(
            "---\nagent: {agent}\ndate: {ts}\ntask: {task_title}\n---\n\n{content}"
        );
        self.write_note(&path, &note)?;
        Ok(PathBuf::from(&path))
    }

    pub fn write_adr(&self, number: u32, title: &str, content: &str) -> Result<PathBuf> {
        let path = format!("adr/{:04}-{}.md", number, title.replace(' ', "-").to_lowercase());
        let ts = chrono::Utc::now().format("%Y-%m-%d");
        let note = format!("# ADR-{:04}: {}\n\n**Date:** {}\n**Status:** Accepted\n\n{}", number, title, ts, content);
        self.write_note(&path, &note)?;
        Ok(PathBuf::from(&path))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}
