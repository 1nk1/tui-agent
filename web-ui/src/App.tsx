import { useState } from "react";
import { useOrchestrator } from "./useOrchestrator";
import { AgentCard } from "./components/AgentCard";
import { TaskBoard } from "./components/TaskBoard";
import { OutputPanel } from "./components/OutputPanel";
import { CommandBar } from "./components/CommandBar";

const PANEL = { background: "#0f0f1a", border: "1px solid #1e1e2e", borderRadius: 10 };
const LABEL: React.CSSProperties = {
  fontSize: 10, fontWeight: 700, letterSpacing: 1.5, color: "#5a5a8a",
  paddingBottom: 8, borderBottom: "1px solid #1e1e2e", marginBottom: 10,
};

export default function App() {
  const { state, connected, retryCount, outputMap, createTask } = useOrchestrator();
  const [activeTaskId, setActiveTaskId] = useState<string | null>(null);

  const currentTaskId = activeTaskId ?? state.running[0]?.id ?? null;
  const currentOutput = currentTaskId ? (outputMap[currentTaskId] ?? "") : "";

  const handleSubmit = (agent: string, title: string, description: string) => {
    createTask(agent, title, description);
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", height: "100vh", overflow: "hidden" }}>
      {/* Title bar */}
      <div style={{
        display: "flex", alignItems: "center", gap: 16,
        padding: "8px 16px", background: "#080810",
        borderBottom: "1px solid #1e1e2e", flexShrink: 0,
      }}>
        <span style={{ color: "#7896f0", fontWeight: 700, fontSize: 15 }}>◈ Agent Orchestrator</span>
        <div style={{ display: "flex", gap: 16, fontSize: 12, color: "#666", marginLeft: 8 }}>
          <span style={{ color: connected ? "#50c878" : retryCount > 0 ? "#f0b840" : "#f05050" }}>
            {connected
              ? "● connected"
              : retryCount > 0
              ? `○ retry #${retryCount} — run ./ao`
              : "○ disconnected"}
          </span>
          <span>agents: <b style={{ color: "#d4d4e8" }}>{state.agents.length}</b></span>
          <span>running: <b style={{ color: "#4eb8f0" }}>{state.running.length}</b></span>
          <span>pending: <b style={{ color: "#f0b840" }}>{state.pending.length}</b></span>
          <span>skills: <b style={{ color: "#d4d4e8" }}>{state.skills_count}</b></span>
          <span style={{ color: "#5a7" }}>total: <b>${state.total_cost_usd.toFixed(4)}</b></span>
        </div>
        {/* MCP status */}
        <div style={{ marginLeft: "auto", display: "flex", gap: 8, fontSize: 11 }}>
          {state.mcp_servers.map(s => (
            <span key={s.name} style={{
              padding: "2px 8px", borderRadius: 10,
              background: s.connected ? "#1a3a2a" : "#2a1a1a",
              color: s.connected ? "#50c878" : "#f05050",
              border: `1px solid ${s.connected ? "#2a4a3a" : "#3a2a2a"}`,
            }}>
              {s.name} {s.connected ? `(${s.tools_count})` : "✗"}
            </span>
          ))}
        </div>
      </div>

      {/* Main content */}
      <div style={{ flex: 1, display: "flex", gap: 12, padding: 12, overflow: "hidden" }}>
        {/* Agents */}
        <div style={{ ...PANEL, width: 220, flexShrink: 0, padding: 12, overflowY: "auto" }}>
          <div style={LABEL}>AGENTS</div>
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            {state.agents.map(a => <AgentCard key={a.id} agent={a} />)}
            {state.agents.length === 0 && (
              <div style={{ color: "#444", fontSize: 12, textAlign: "center", paddingTop: 20 }}>
                No agents loaded
              </div>
            )}
          </div>
        </div>

        {/* Task Board */}
        <div style={{ ...PANEL, flex: "0 0 380px", padding: 12, overflow: "hidden", display: "flex", flexDirection: "column" }}>
          <div style={LABEL}>TASKS</div>
          <div style={{ flex: 1, overflow: "hidden" }}>
            <TaskBoard pending={state.pending} running={state.running} done={state.done} />
          </div>
        </div>

        {/* Output */}
        <div style={{ ...PANEL, flex: 1, padding: 12, overflow: "hidden", display: "flex", flexDirection: "column" }}>
          {/* Running task tabs */}
          {state.running.length > 0 && (
            <div style={{ display: "flex", gap: 6, marginBottom: 10, flexWrap: "wrap" }}>
              {state.running.map(t => (
                <button
                  key={t.id}
                  onClick={() => setActiveTaskId(t.id)}
                  style={{
                    background: currentTaskId === t.id ? "#1e2e5a" : "#111118",
                    color: currentTaskId === t.id ? "#9ab0ff" : "#666",
                    border: `1px solid ${currentTaskId === t.id ? "#3a4a9a" : "#2a2a3a"}`,
                    borderRadius: 6, padding: "3px 10px", fontSize: 11,
                    fontFamily: "inherit", cursor: "pointer",
                  }}
                >
                  ● {t.title.slice(0, 18)}
                </button>
              ))}
            </div>
          )}
          <OutputPanel
            taskId={currentTaskId}
            output={currentOutput}
            logTail={state.log_tail}
          />
        </div>
      </div>

      {/* Command bar */}
      <CommandBar onSubmit={handleSubmit} />
    </div>
  );
}
