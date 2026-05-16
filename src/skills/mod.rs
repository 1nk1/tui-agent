use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub content: String,
    pub triggers: Vec<String>,
}

impl Skill {
    /// Parse a skill .md file (frontmatter + body)
    fn from_markdown(name: String, content: &str) -> Self {
        let description = content.lines()
            .find(|l| l.starts_with("description:") || l.starts_with("# "))
            .and_then(|l| l.split_once(':').map(|(_, v)| v.trim().to_string()))
            .or_else(|| content.lines().next().map(|l| l.trim_start_matches('#').trim().to_string()))
            .unwrap_or_default();

        let triggers: Vec<String> = content.lines()
            .find(|l| l.starts_with("triggers:"))
            .and_then(|l| l.split_once(':').map(|(_, v)| v.trim().to_string()))
            .map(|s| s.split(',').map(|t| t.trim().to_string()).collect())
            .unwrap_or_default();

        Self {
            name,
            description,
            content: content.to_string(),
            triggers,
        }
    }
}

pub struct SkillRegistry {
    skills: HashMap<String, Skill>,
}

impl SkillRegistry {
    pub fn load(dir: &Path) -> Result<Self> {
        let mut skills = HashMap::new();

        if !dir.exists() {
            return Ok(Self { skills });
        }

        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("md") {
                let name = path.file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_string();
                if let Ok(content) = std::fs::read_to_string(&path) {
                    let skill = Skill::from_markdown(name.clone(), &content);
                    skills.insert(name, skill);
                }
            }
        }

        tracing::info!("Loaded {} skills from {}", skills.len(), dir.display());
        Ok(Self { skills })
    }

    pub fn get(&self, name: &str) -> Option<&Skill> {
        self.skills.get(name)
    }

    pub fn all(&self) -> impl Iterator<Item = &Skill> {
        self.skills.values()
    }

    pub fn count(&self) -> usize {
        self.skills.len()
    }

    pub fn names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.skills.keys().map(|s| s.as_str()).collect();
        names.sort();
        names
    }

    pub fn search(&self, query: &str) -> Vec<&Skill> {
        let q = query.to_lowercase();
        self.skills.values()
            .filter(|s| {
                s.name.to_lowercase().contains(&q)
                    || s.description.to_lowercase().contains(&q)
                    || s.triggers.iter().any(|t| t.to_lowercase().contains(&q))
            })
            .collect()
    }
}
