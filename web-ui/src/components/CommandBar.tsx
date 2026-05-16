import { useState, type KeyboardEvent } from "react";

const AGENTS = ["coder", "test", "bug", "scout", "review", "doc", "qa", "knowledge"];

interface Props {
  onSubmit: (agent: string, title: string, description: string) => void;
}

export function CommandBar({ onSubmit }: Props) {
  const [input, setInput] = useState("");
  const [agent, setAgent] = useState("coder");

  const handleKey = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter" && input.trim()) {
      onSubmit(agent, input.trim(), input.trim());
      setInput("");
    }
  };

  return (
    <div style={{
      display: "flex",
      gap: 8,
      padding: "10px 16px",
      background: "#0d0d15",
      borderTop: "1px solid #1e1e2e",
      alignItems: "center",
    }}>
      <select
        value={agent}
        onChange={e => setAgent(e.target.value)}
        style={{
          background: "#1a1a2e",
          color: "#7896f0",
          border: "1px solid #2a2a4a",
          borderRadius: 6,
          padding: "6px 10px",
          fontSize: 12,
          fontFamily: "inherit",
          cursor: "pointer",
        }}
      >
        {AGENTS.map(a => (
          <option key={a} value={a}>{a}</option>
        ))}
      </select>

      <input
        value={input}
        onChange={e => setInput(e.target.value)}
        onKeyDown={handleKey}
        placeholder="Task description… (Enter to submit)"
        style={{
          flex: 1,
          background: "#111118",
          color: "#d4d4e8",
          border: "1px solid #2a2a3a",
          borderRadius: 6,
          padding: "6px 12px",
          fontSize: 13,
          fontFamily: "inherit",
          outline: "none",
        }}
      />

      <button
        onClick={() => { if (input.trim()) { onSubmit(agent, input.trim(), input.trim()); setInput(""); } }}
        style={{
          background: "#2a3a7a",
          color: "#9ab0ff",
          border: "1px solid #3a4a9a",
          borderRadius: 6,
          padding: "6px 16px",
          fontSize: 12,
          fontFamily: "inherit",
          cursor: "pointer",
        }}
      >
        ▶ Run
      </button>
    </div>
  );
}
