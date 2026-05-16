import { useEffect, useRef } from "react";

interface Props {
  taskId: string | null;
  output: string;
  logTail: string[];
}

export function OutputPanel({ taskId, output, logTail }: Props) {
  const scrollRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const el = scrollRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [output, logTail]);

  const lines = taskId ? output.split("\n") : logTail;

  return (
    <div style={{
      flex: 1,
      overflow: "hidden",
      display: "flex",
      flexDirection: "column",
      fontFamily: "inherit",
      fontSize: 12,
    }}>
      <div style={{
        fontSize: 10,
        fontWeight: 700,
        letterSpacing: 1.5,
        color: "#5a5a8a",
        paddingBottom: 6,
        borderBottom: "1px solid #1e1e2e",
        marginBottom: 8,
      }}>
        {taskId ? `OUTPUT — ${taskId.slice(0, 8)}` : "LOGS"}
      </div>
      <div
        ref={scrollRef}
        style={{
          flex: 1,
          overflowY: "auto",
          lineHeight: 1.55,
          whiteSpace: "pre-wrap",
          wordBreak: "break-word",
        }}
      >
        {lines.map((line, i) => (
          <div key={i} style={{ color: lineColor(line) }}>{line}</div>
        ))}
      </div>
    </div>
  );
}

function lineColor(line: string): string {
  if (line.includes("✗") || line.includes("error") || line.includes("failed")) return "#f05050";
  if (line.includes("✓") || line.includes("done")) return "#50c878";
  if (line.includes("[tool:")) return "#7896f0";
  if (line.includes("▶") || line.includes("pid=")) return "#4eb8f0";
  if (line.startsWith("[")) return "#666";
  return "#c4c4d8";
}
