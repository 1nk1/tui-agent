import { Component, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";

class ErrorBoundary extends Component<{ children: ReactNode }, { error: string | null }> {
  state = { error: null };
  static getDerivedStateFromError(e: Error) { return { error: e.message }; }
  render() {
    if (this.state.error) {
      return (
        <div style={{
          padding: 32, fontFamily: "monospace",
          background: "#0a0a0f", color: "#f05050",
          height: "100vh", whiteSpace: "pre-wrap",
        }}>
          <div style={{ color: "#7896f0", marginBottom: 16 }}>◈ Agent Orchestrator — Runtime Error</div>
          {this.state.error}
        </div>
      );
    }
    return this.props.children;
  }
}

const root = document.getElementById("root");
if (!root) throw new Error("No #root element in HTML");

createRoot(root).render(
  <ErrorBoundary>
    <App />
  </ErrorBoundary>
);
