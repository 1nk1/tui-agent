use anyhow::Result;
use rusqlite::{Connection, params};
use std::path::Path;
use uuid::Uuid;

use super::types::Task;

pub struct TaskStore {
    conn: Connection,
}

impl TaskStore {
    pub fn open(path: &Path) -> Result<Self> {
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
        let conn = Connection::open(path)?;
        let store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<()> {
        self.conn.execute_batch("
            CREATE TABLE IF NOT EXISTS tasks (
                id          TEXT PRIMARY KEY,
                title       TEXT NOT NULL,
                description TEXT NOT NULL,
                agent_kind  TEXT NOT NULL,
                priority    INTEGER NOT NULL DEFAULT 1,
                status      TEXT NOT NULL DEFAULT 'pending',
                output      TEXT,
                created_at  TEXT NOT NULL,
                finished_at TEXT,
                error       TEXT
            );

            CREATE TABLE IF NOT EXISTS task_output_chunks (
                id         INTEGER PRIMARY KEY AUTOINCREMENT,
                task_id    TEXT NOT NULL,
                chunk      TEXT NOT NULL,
                ts         TEXT NOT NULL,
                FOREIGN KEY (task_id) REFERENCES tasks(id)
            );

            CREATE INDEX IF NOT EXISTS idx_tasks_status ON tasks(status);
            CREATE INDEX IF NOT EXISTS idx_chunks_task ON task_output_chunks(task_id);
        ")?;
        Ok(())
    }

    pub fn insert_task(&self, task: &Task) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO tasks (id, title, description, agent_kind, priority, status, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                task.id.to_string(),
                task.title,
                task.description,
                format!("{:?}", task.agent_kind),
                task.priority as i32,
                task.status.label(),
                task.created_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn update_status(&self, task_id: Uuid, status: &str, error: Option<&str>) -> Result<()> {
        let finished_at = if matches!(status, "done" | "failed" | "cancelled") {
            Some(chrono::Utc::now().to_rfc3339())
        } else {
            None
        };

        self.conn.execute(
            "UPDATE tasks SET status = ?1, finished_at = ?2, error = ?3 WHERE id = ?4",
            params![status, finished_at, error, task_id.to_string()],
        )?;
        Ok(())
    }

    pub fn append_output(&self, task_id: Uuid, chunk: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO task_output_chunks (task_id, chunk, ts) VALUES (?1, ?2, ?3)",
            params![task_id.to_string(), chunk, chrono::Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn get_output(&self, task_id: Uuid) -> Result<String> {
        let mut stmt = self.conn.prepare(
            "SELECT chunk FROM task_output_chunks WHERE task_id = ?1 ORDER BY id"
        )?;
        let chunks: Vec<String> = stmt.query_map(params![task_id.to_string()], |row| {
            row.get::<_, String>(0)
        })?.filter_map(|r| r.ok()).collect();
        Ok(chunks.join(""))
    }

    pub fn recent_tasks(&self, limit: usize) -> Result<Vec<(String, String, String, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, status, created_at FROM tasks ORDER BY created_at DESC LIMIT ?1"
        )?;
        let rows: Vec<_> = stmt.query_map(params![limit as i64], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?.filter_map(|r| r.ok()).collect();
        Ok(rows)
    }

    pub fn save_final_output(&self, task_id: Uuid, output: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE tasks SET output = ?1 WHERE id = ?2",
            params![output, task_id.to_string()],
        )?;
        Ok(())
    }
}
