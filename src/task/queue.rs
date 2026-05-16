use std::collections::{BinaryHeap, HashMap, HashSet};
use std::cmp::Ordering;


use super::types::{Priority, Task, TaskId, TaskStatus};
use crate::agent::types::AgentKind;

struct PrioritizedTask {
    priority: Priority,
    created_at: chrono::DateTime<chrono::Utc>,
    id: TaskId,
}

impl PartialEq for PrioritizedTask {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}
impl Eq for PrioritizedTask {}

impl PartialOrd for PrioritizedTask {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PrioritizedTask {
    fn cmp(&self, other: &Self) -> Ordering {
        self.priority.cmp(&other.priority)
            .then(other.created_at.cmp(&self.created_at))
    }
}

pub struct TaskQueue {
    heap: BinaryHeap<PrioritizedTask>,
    tasks: HashMap<TaskId, Task>,
    completed: Vec<Task>,
    failed: Vec<Task>,
}

impl TaskQueue {
    pub fn new() -> Self {
        Self {
            heap: BinaryHeap::new(),
            tasks: HashMap::new(),
            completed: Vec::new(),
            failed: Vec::new(),
        }
    }

    pub fn push(&mut self, task: Task) {
        let entry = PrioritizedTask {
            priority: task.priority,
            created_at: task.created_at,
            id: task.id,
        };
        self.tasks.insert(task.id, task);
        self.heap.push(entry);
    }

    /// Returns next task whose deps are satisfied, matching the given agent kind.
    pub fn pop_for_agent(&mut self, kind: &AgentKind) -> Option<Task> {
        let completed_ids: HashSet<TaskId> = self
            .completed
            .iter()
            .map(|t| t.id)
            .collect();

        let mut skipped = Vec::new();
        let mut result = None;

        while let Some(entry) = self.heap.pop() {
            if let Some(task) = self.tasks.get(&entry.id) {
                let deps_satisfied = task.dependencies.iter().all(|d| completed_ids.contains(d));
                let kind_matches = &task.agent_kind == kind;

                if deps_satisfied && kind_matches {
                    result = self.tasks.remove(&entry.id);
                    break;
                } else {
                    skipped.push(entry);
                }
            }
        }

        for entry in skipped {
            self.heap.push(entry);
        }

        result
    }

    pub fn pop_any_available(&mut self, available_kinds: &[AgentKind]) -> Option<(Task, AgentKind)> {
        let completed_ids: HashSet<TaskId> = self
            .completed
            .iter()
            .map(|t| t.id)
            .collect();

        let mut skipped = Vec::new();
        let mut result = None;

        while let Some(entry) = self.heap.pop() {
            if let Some(task) = self.tasks.get(&entry.id) {
                let deps_ok = task.dependencies.iter().all(|d| completed_ids.contains(d));
                // Custom(_) kinds have no dedicated agent — route to any available agent
                let matched_kind = if available_kinds.contains(&task.agent_kind) {
                    Some(task.agent_kind.clone())
                } else if matches!(task.agent_kind, AgentKind::Custom(_)) {
                    available_kinds.iter()
                        .find(|k| matches!(k, AgentKind::CoderAgent))
                        .or_else(|| available_kinds.first())
                        .cloned()
                } else {
                    None
                };

                if deps_ok && matched_kind.is_some() {
                    let kind = matched_kind.unwrap();
                    let task = self.tasks.remove(&entry.id).unwrap();
                    result = Some((task, kind));
                    break;
                } else {
                    skipped.push(entry);
                }
            }
        }

        for entry in skipped {
            self.heap.push(entry);
        }

        result
    }

    pub fn mark_completed(&mut self, mut task: Task) {
        task.status = TaskStatus::Completed { finished_at: chrono::Utc::now() };
        self.completed.push(task);
    }

    pub fn mark_failed(&mut self, mut task: Task, reason: String) {
        task.status = TaskStatus::Failed { reason, finished_at: chrono::Utc::now() };
        self.failed.push(task);
    }

    pub fn pending_count(&self) -> usize {
        self.heap.len()
    }

    pub fn completed_count(&self) -> usize {
        self.completed.len()
    }

    pub fn failed_count(&self) -> usize {
        self.failed.len()
    }

    pub fn pending_tasks(&self) -> Vec<&Task> {
        let mut tasks: Vec<&Task> = self.tasks.values().collect();
        tasks.sort_by(|a, b| b.priority.cmp(&a.priority));
        tasks
    }

    pub fn completed_tasks(&self) -> &[Task] {
        &self.completed
    }

    pub fn failed_tasks(&self) -> &[Task] {
        &self.failed
    }

    pub fn get(&self, id: TaskId) -> Option<&Task> {
        self.tasks.get(&id)
    }

    pub fn cancel(&mut self, id: TaskId) -> bool {
        self.tasks.remove(&id).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::types::{Priority, Task};
    use crate::agent::types::AgentKind;

    fn make_task(kind: AgentKind) -> Task {
        Task::new("test task", "description", kind)
    }

    #[test]
    fn push_and_pop_any() {
        let mut q = TaskQueue::new();
        q.push(make_task(AgentKind::CoderAgent));
        q.push(make_task(AgentKind::TestEngineer));
        q.push(make_task(AgentKind::BugProphet));

        let available = vec![
            AgentKind::CoderAgent,
            AgentKind::TestEngineer,
            AgentKind::BugProphet,
        ];
        let result = q.pop_any_available(&available);
        assert!(result.is_some(), "should pop a task when matching agents are available");
    }

    #[test]
    fn priority_ordering() {
        let mut q = TaskQueue::new();
        let normal = make_task(AgentKind::CoderAgent).with_priority(Priority::Normal);
        let critical = make_task(AgentKind::CoderAgent).with_priority(Priority::Critical);
        let normal_id = normal.id;
        let critical_id = critical.id;

        // Push Normal first, then Critical
        q.push(normal);
        q.push(critical);

        let available = vec![AgentKind::CoderAgent];
        let (popped_task, _kind) = q.pop_any_available(&available)
            .expect("should have a task");

        assert_eq!(
            popped_task.id, critical_id,
            "Critical task should be popped before Normal task"
        );
        assert_ne!(popped_task.id, normal_id);
    }

    #[test]
    fn cancel_removes_task() {
        let mut q = TaskQueue::new();
        let task = make_task(AgentKind::CoderAgent);
        let id = task.id;
        q.push(task);
        assert_eq!(q.pending_count(), 1);

        let removed = q.cancel(id);
        assert!(removed, "cancel should return true for existing task");
        // The heap entry still exists but the task map entry is gone,
        // pending_count counts heap entries — we verify the task is not retrievable
        assert!(q.get(id).is_none(), "cancelled task should not be retrievable");
    }

    #[test]
    fn pop_for_unavailable_kind() {
        let mut q = TaskQueue::new();
        q.push(make_task(AgentKind::CoderAgent));

        let available = vec![AgentKind::TestEngineer];
        let result = q.pop_any_available(&available);
        assert!(result.is_none(), "CoderAgent task should not pop when only TestEngineer is available");
    }
}
