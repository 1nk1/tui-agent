export interface AgentSnap {
  id: string;
  kind: string;
  status: "idle" | "running" | "paused" | "error";
  tasks_completed: number;
  tasks_failed: number;
  output_tokens: number;
  cost_usd: number;
  active_task_id: string | null;
  active_seconds: number | null;
}

export interface TaskSnap {
  id: string;
  title: string;
  agent: string;
  priority: "low" | "normal" | "high" | "critical";
  status: "pending" | "queued" | "running" | "done" | "failed" | "cancelled";
  elapsed_secs: number | null;
  output_tokens: number;
  created_at: string;
}

export interface McpSnap {
  name: string;
  connected: boolean;
  tools_count: number;
  error: string | null;
}

export interface StateSnapshot {
  agents: AgentSnap[];
  pending: TaskSnap[];
  running: TaskSnap[];
  done: TaskSnap[];
  mcp_servers: McpSnap[];
  skills_count: number;
  log_tail: string[];
  total_cost_usd: number;
}

export type WsEvent =
  | { type: "state_sync"; agents: AgentSnap[]; pending: TaskSnap[]; running: TaskSnap[]; done: TaskSnap[]; mcp_servers: McpSnap[]; skills_count: number; log_tail: string[]; total_cost_usd: number }
  | { type: "log_line"; line: string }
  | { type: "output_chunk"; task_id: string; text: string }
  | { type: "agent_update"; [k: string]: unknown }
  | { type: "task_update"; [k: string]: unknown }
  | { type: "task_done"; [k: string]: unknown }
  | { type: "task_created"; [k: string]: unknown }
  | { type: "mcp_update"; [k: string]: unknown };
