import type { TaskSnap } from "../types";

const PRIORITY_COLOR: Record<string, string> = {
  critical: "#f05050", high: "#f0b840", normal: "#888", low: "#5a5a7a",
};

interface TaskCardProps { task: TaskSnap; }

function TaskCard({ task }: TaskCardProps) {
  const pColor = PRIORITY_COLOR[task.priority] ?? "#888";
  return (
    <div style={{
      background: "#111118",
      border: "1px solid #2a2a3a",
      borderLeft: `3px solid ${pColor}`,
      borderRadius: 6,
      padding: "7px 10px",
      marginBottom: 6,
      fontSize: 12,
    }}>
      <div style={{ fontWeight: 500, color: "#d4d4e8", marginBottom: 3 }}>
        {task.title.length > 40 ? task.title.slice(0, 39) + "…" : task.title}
      </div>
      <div style={{ display: "flex", gap: 8, color: "#666" }}>
        <span style={{ color: "#7896f0" }}>{task.agent}</span>
        {task.elapsed_secs != null && <span>⏱ {task.elapsed_secs}s</span>}
        {task.output_tokens > 0 && <span>{task.output_tokens}t</span>}
      </div>
    </div>
  );
}

interface ColumnProps { title: string; tasks: TaskSnap[]; accent: string; }

function Column({ title, tasks, accent }: ColumnProps) {
  return (
    <div style={{ flex: 1, display: "flex", flexDirection: "column", minWidth: 0 }}>
      <div style={{
        fontSize: 11,
        fontWeight: 700,
        letterSpacing: 1.5,
        color: accent,
        paddingBottom: 8,
        borderBottom: `1px solid ${accent}33`,
        marginBottom: 10,
      }}>
        {title} <span style={{ opacity: 0.5 }}>({tasks.length})</span>
      </div>
      <div style={{ overflowY: "auto", flex: 1 }}>
        {tasks.length === 0
          ? <div style={{ color: "#444", fontSize: 11, textAlign: "center", paddingTop: 20 }}>empty</div>
          : tasks.map(t => <TaskCard key={t.id} task={t} />)
        }
      </div>
    </div>
  );
}

interface Props { pending: TaskSnap[]; running: TaskSnap[]; done: TaskSnap[]; }

export function TaskBoard({ pending, running, done }: Props) {
  return (
    <div style={{ display: "flex", gap: 16, height: "100%", overflow: "hidden" }}>
      <Column title="PENDING" tasks={pending} accent="#f0b840" />
      <Column title="RUNNING" tasks={running} accent="#4eb8f0" />
      <Column title="DONE" tasks={done.slice(0, 20)} accent="#50c878" />
    </div>
  );
}
