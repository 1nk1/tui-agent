import type { AgentSnap } from "../types";

const STATUS_COLOR: Record<string, string> = {
  idle: "#5a5a7a",
  running: "#4eb8f0",
  error: "#f05050",
  paused: "#f0b840",
};

const AGENT_ICON: Record<string, string> = {
  CoderAgent: "󰌠", TestEngineer: "󰙨", BugProphet: "󰍉",
  CodeReviewer: "󰈈", ContextScout: "󰍞", DocWriter: "󱞁",
  QAArchitect: "󰙨", KnowledgeKeeper: "󰓾",
};

interface Props { agent: AgentSnap; }

export function AgentCard({ agent }: Props) {
  const color = STATUS_COLOR[agent.status] ?? "#5a5a7a";
  const isRunning = agent.status === "running";

  return (
    <div style={{
      border: `1px solid ${isRunning ? color : "#2a2a3a"}`,
      borderRadius: 8,
      padding: "10px 14px",
      background: isRunning ? "rgba(78,184,240,0.05)" : "#111118",
      transition: "border-color 0.2s",
    }}>
      <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 6 }}>
        <span style={{ fontSize: 18, opacity: 0.8 }}>{AGENT_ICON[agent.kind] ?? "󰚩"}</span>
        <span style={{ fontWeight: 600, color: "#d4d4e8" }}>{agent.kind}</span>
        <span style={{
          marginLeft: "auto",
          fontSize: 11,
          padding: "1px 7px",
          borderRadius: 10,
          background: color + "22",
          color,
          border: `1px solid ${color}44`,
        }}>
          {isRunning ? `● ${agent.active_seconds ?? 0}s` : agent.status}
        </span>
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 4, fontSize: 12, color: "#888" }}>
        <span>✓ {agent.tasks_completed} done</span>
        <span>{agent.tasks_failed > 0 ? `✗ ${agent.tasks_failed} fail` : ""}</span>
        <span>{agent.output_tokens > 0 ? `${(agent.output_tokens / 1000).toFixed(1)}k tok` : "0 tok"}</span>
        <span style={{ color: "#5a7" }}>${agent.cost_usd.toFixed(4)}</span>
      </div>
    </div>
  );
}
