use std::collections::HashMap;
use uuid::Uuid;

use super::types::{AgentDefinition, AgentInstance, AgentKind, AgentStatus, TokenUsage};
use crate::task::types::TaskId;

pub struct AgentPool {
    agents: HashMap<Uuid, AgentInstance>,
    max_parallel: usize,
}

impl AgentPool {
    pub fn new(max_parallel: usize) -> Self {
        Self {
            agents: HashMap::new(),
            max_parallel,
        }
    }

    pub fn spawn(&mut self, definition: AgentDefinition) -> Uuid {
        let instance = AgentInstance::new(definition);
        let id = instance.id;
        self.agents.insert(id, instance);
        id
    }

    pub fn get(&self, id: Uuid) -> Option<&AgentInstance> {
        self.agents.get(&id)
    }

    pub fn get_mut(&mut self, id: Uuid) -> Option<&mut AgentInstance> {
        self.agents.get_mut(&id)
    }

    pub fn all(&self) -> impl Iterator<Item = &AgentInstance> {
        self.agents.values()
    }

    pub fn available_of_kind(&self, kind: &AgentKind) -> Option<Uuid> {
        self.agents.values()
            .find(|a| a.kind() == kind && a.status.is_available())
            .map(|a| a.id)
    }

    pub fn running_count(&self) -> usize {
        self.agents.values()
            .filter(|a| matches!(a.status, AgentStatus::Running { .. }))
            .count()
    }

    pub fn has_capacity(&self) -> bool {
        self.running_count() < self.max_parallel
    }

    pub fn mark_running(&mut self, id: Uuid, task_id: TaskId) {
        if let Some(agent) = self.agents.get_mut(&id) {
            agent.status = AgentStatus::Running {
                task_id,
                started_at: chrono::Utc::now(),
            };
            agent.last_active = Some(chrono::Utc::now());
        }
    }

    pub fn mark_idle(&mut self, id: Uuid) {
        if let Some(agent) = self.agents.get_mut(&id) {
            agent.status = AgentStatus::Idle;
            agent.last_active = Some(chrono::Utc::now());
        }
    }

    pub fn mark_completed(&mut self, id: Uuid) {
        if let Some(agent) = self.agents.get_mut(&id) {
            agent.status = AgentStatus::Idle;
            agent.tasks_completed += 1;
            agent.last_active = Some(chrono::Utc::now());
        }
    }

    pub fn mark_failed(&mut self, id: Uuid, error: String) {
        if let Some(agent) = self.agents.get_mut(&id) {
            agent.status = AgentStatus::Error(error);
            agent.tasks_failed += 1;
        }
    }

    pub fn add_token_usage(&mut self, id: Uuid, usage: &TokenUsage) {
        if let Some(agent) = self.agents.get_mut(&id) {
            agent.token_usage.add(usage);
        }
    }

    pub fn total_cost_usd(&self) -> f64 {
        self.agents.values().map(|a| a.token_usage.estimated_cost_usd()).sum()
    }

    pub fn sorted_by_kind(&self) -> Vec<&AgentInstance> {
        let mut agents: Vec<&AgentInstance> = self.agents.values().collect();
        agents.sort_by_key(|a| a.definition.kind.display_name());
        agents
    }

    pub fn capacity(&self) -> usize {
        self.max_parallel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::types::{AgentCapabilities, AgentDefinition, AgentKind};

    fn test_agent_def(kind: AgentKind) -> AgentDefinition {
        AgentDefinition {
            kind,
            system_prompt: "test".into(),
            model: None,
            temperature: None,
            capabilities: AgentCapabilities::default(),
        }
    }

    #[test]
    fn spawn_and_count() {
        let mut pool = AgentPool::new(10);
        pool.spawn(test_agent_def(AgentKind::CoderAgent));
        pool.spawn(test_agent_def(AgentKind::TestEngineer));
        pool.spawn(test_agent_def(AgentKind::BugProphet));
        assert_eq!(pool.all().count(), 3);
    }

    #[test]
    fn available_of_kind_found() {
        let mut pool = AgentPool::new(10);
        pool.spawn(test_agent_def(AgentKind::CoderAgent));
        let found = pool.available_of_kind(&AgentKind::CoderAgent);
        assert!(found.is_some(), "freshly spawned CoderAgent should be available");
    }

    #[test]
    fn mark_running_makes_unavailable() {
        let mut pool = AgentPool::new(10);
        let id = pool.spawn(test_agent_def(AgentKind::CoderAgent));
        let task_id = uuid::Uuid::new_v4();
        pool.mark_running(id, task_id);
        let found = pool.available_of_kind(&AgentKind::CoderAgent);
        assert!(found.is_none(), "running agent should not be available");
    }

    #[test]
    fn mark_completed_restores() {
        let mut pool = AgentPool::new(10);
        let id = pool.spawn(test_agent_def(AgentKind::CoderAgent));
        let task_id = uuid::Uuid::new_v4();
        pool.mark_running(id, task_id);
        pool.mark_completed(id);
        let found = pool.available_of_kind(&AgentKind::CoderAgent);
        assert!(found.is_some(), "completed agent should be available again");
    }

    #[test]
    fn capacity_with_max2() {
        let mut pool = AgentPool::new(2);
        let id1 = pool.spawn(test_agent_def(AgentKind::CoderAgent));
        let id2 = pool.spawn(test_agent_def(AgentKind::CoderAgent));
        pool.spawn(test_agent_def(AgentKind::CoderAgent));

        let task1 = uuid::Uuid::new_v4();
        let task2 = uuid::Uuid::new_v4();
        pool.mark_running(id1, task1);
        pool.mark_running(id2, task2);

        assert!(!pool.has_capacity(), "pool with max_parallel=2 and 2 running agents should have no capacity");
    }
}
